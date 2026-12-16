/**
 * Shared types, R2 limits, rate-limiting, and crypto helpers for Cloudflare Pages Functions.
 * Prefixed with `_` so Cloudflare Pages Functions does not expose it as a route.
 */

export interface R2ObjectBody {
  text(): Promise<string>;
  json<T = unknown>(): Promise<T>;
}

export interface R2PutOptions {
  httpMetadata?: {
    contentType?: string;
    cacheControl?: string;
  };
}

export interface R2BucketLike {
  get(key: string): Promise<R2ObjectBody | null>;
  put(key: string, value: string, options?: R2PutOptions): Promise<unknown>;
}

export interface Env {
  NGRS_PLAYGROUND_R2?: R2BucketLike;
  PLAYGROUND_MAX_BYTES?: string;
  PLAYGROUND_PREVIEW_MAX_BYTES?: string;
  PLAYGROUND_MAX_FILES?: string;
  PLAYGROUND_IP_WRITE_LIMIT?: string;
  PLAYGROUND_IP_WINDOW_SEC?: string;
  PLAYGROUND_DAILY_WRITE_LIMIT?: string;
  PLAYGROUND_GET_CACHE_TTL?: string;
  PLAYGROUND_WRITES_DISABLED?: string;
  PLAYGROUND_PREVIEW_DOMAIN?: string;
  PLAYGROUND_PREVIEW_BASE_URL?: string;
}

export interface PagesContext<E = Env> {
  request: Request;
  env: E;
  params: Record<string, string | string[] | undefined>;
}

export interface PlaygroundLimits {
  maxBytes: number;
  previewMaxBytes: number;
  maxFiles: number;
  ipWriteLimit: number;
  ipWindowSec: number;
  dailyWriteLimit: number;
  getCacheTtl: number;
  writesDisabled: boolean;
}

export const DEFAULT_LIMITS: PlaygroundLimits = {
  maxBytes: 1_048_576, // 1 MB
  previewMaxBytes: 4_194_304, // 4 MB
  maxFiles: 100,
  ipWriteLimit: 10,
  ipWindowSec: 600, // 10 min
  dailyWriteLimit: 1000,
  getCacheTtl: 3600, // 1 hour
  writesDisabled: false,
};

const ID_ALPHABET = 'abcdefghijkmnopqrstuvwxyz23456789';

export function parsePositiveInt(raw: string | undefined, fallback: number): number {
  const n = Number(raw);
  return Number.isFinite(n) && n >= 0 ? Math.floor(n) : fallback;
}

export function readLimits(env: Env | undefined): PlaygroundLimits {
  return {
    maxBytes: parsePositiveInt(env?.PLAYGROUND_MAX_BYTES, DEFAULT_LIMITS.maxBytes),
    previewMaxBytes: parsePositiveInt(env?.PLAYGROUND_PREVIEW_MAX_BYTES, DEFAULT_LIMITS.previewMaxBytes),
    maxFiles: parsePositiveInt(env?.PLAYGROUND_MAX_FILES, DEFAULT_LIMITS.maxFiles),
    ipWriteLimit: parsePositiveInt(env?.PLAYGROUND_IP_WRITE_LIMIT, DEFAULT_LIMITS.ipWriteLimit),
    ipWindowSec: parsePositiveInt(env?.PLAYGROUND_IP_WINDOW_SEC, DEFAULT_LIMITS.ipWindowSec),
    dailyWriteLimit: parsePositiveInt(env?.PLAYGROUND_DAILY_WRITE_LIMIT, DEFAULT_LIMITS.dailyWriteLimit),
    getCacheTtl: parsePositiveInt(env?.PLAYGROUND_GET_CACHE_TTL, DEFAULT_LIMITS.getCacheTtl),
    writesDisabled: String(env?.PLAYGROUND_WRITES_DISABLED || '').toLowerCase() === 'true',
  };
}

export function json(data: unknown, status = 200, extraHeaders?: Record<string, string>): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      'Content-Type': 'application/json; charset=utf-8',
      'Cache-Control': 'no-store',
      ...extraHeaders,
    },
  });
}

export function randomToken(len: number): string {
  const bytes = new Uint8Array(len);
  crypto.getRandomValues(bytes);
  let out = '';
  for (let i = 0; i < len; i++) {
    out += ID_ALPHABET[bytes[i] % ID_ALPHABET.length];
  }
  return out;
}

export async function sha256Hex(input: string): Promise<string> {
  const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(input));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('');
}

export function sanitizeId(raw: unknown): string | null {
  const id = String(raw || '').trim().toLowerCase();
  return /^[a-z0-9_-]{4,32}$/.test(id) ? id : null;
}

export function getEdgeCache(): Cache | null {
  try {
    return (globalThis as { caches?: { default?: Cache } }).caches?.default ?? null;
  } catch {
    return null;
  }
}

export async function checkAndIncrementCounter(
  cache: Cache | null,
  keyUrl: string,
  limit: number,
  ttlSeconds: number,
): Promise<boolean> {
  if (!cache || limit <= 0 || ttlSeconds <= 0) return true;
  const req = new Request(keyUrl, { method: 'GET' });
  const existing = await cache.match(req);
  const count = existing ? Number(await existing.text()) || 0 : 0;
  if (count >= limit) return false;
  await cache.put(
    req,
    new Response(String(count + 1), {
      headers: { 'Cache-Control': `public, max-age=${ttlSeconds}` },
    }),
  );
  return true;
}

export async function enforceWriteRateLimits(
  request: Request,
  edgeCache: Cache | null,
  limits: PlaygroundLimits,
): Promise<Response | null> {
  const clientIp = request.headers.get('cf-connecting-ip') || 'unknown';
  const origin = new URL(request.url).origin;
  const ipBucket = Math.floor(Date.now() / 1000 / Math.max(1, limits.ipWindowSec));
  const ipOk = await checkAndIncrementCounter(
    edgeCache,
    `${origin}/__internal_rl/ip/${encodeURIComponent(clientIp)}/${ipBucket}`,
    limits.ipWriteLimit,
    limits.ipWindowSec,
  );
  if (!ipOk) {
    return json(
      {
        error: 'Too many saves from this IP. Please wait a few minutes and try again.',
        code: 'RATE_LIMITED',
      },
      429,
      { 'Retry-After': String(limits.ipWindowSec) },
    );
  }

  const dayKey = new Date().toISOString().slice(0, 10);
  const dailyOk = await checkAndIncrementCounter(
    edgeCache,
    `${origin}/__internal_rl/daily/${dayKey}`,
    limits.dailyWriteLimit,
    86_400,
  );
  if (!dailyOk) {
    return json(
      {
        error: 'Daily cloud save quota reached. Please copy a #vfs link via Share instead.',
        code: 'DAILY_QUOTA_EXCEEDED',
      },
      429,
    );
  }
  return null;
}
