/**
 * Cloudflare Pages Function backed by R2 (`NGRS_PLAYGROUND_R2`) for saving,
 * loading, updating, and forking `/playground` workspaces.
 *
 * All resource limits can be configured in `docs/wrangler.toml` (`[vars]`)
 * or overridden live in Cloudflare Dashboard -> Pages -> Settings -> Environment variables.
 */

interface R2ObjectBody {
  json<T = unknown>(): Promise<T>;
}

interface R2PutOptions {
  httpMetadata?: {
    contentType?: string;
  };
}

interface R2BucketLike {
  get(key: string): Promise<R2ObjectBody | null>;
  put(key: string, value: string, options?: R2PutOptions): Promise<unknown>;
}

export interface Env {
  NGRS_PLAYGROUND_R2?: R2BucketLike;
  PLAYGROUND_MAX_BYTES?: string;
  PLAYGROUND_MAX_FILES?: string;
  PLAYGROUND_IP_WRITE_LIMIT?: string;
  PLAYGROUND_IP_WINDOW_SEC?: string;
  PLAYGROUND_DAILY_WRITE_LIMIT?: string;
  PLAYGROUND_GET_CACHE_TTL?: string;
  PLAYGROUND_WRITES_DISABLED?: string;
}

export interface PagesContext<E = Env> {
  request: Request;
  env: E;
  params: Record<string, string | string[] | undefined>;
}

interface WorkspaceRequestBody {
  title?: unknown;
  presetId?: unknown;
  forkedFrom?: unknown;
  files?: unknown;
}

interface WorkspaceRecord {
  id: string;
  title: string;
  presetId: string;
  forkedFrom: string | null;
  files: Record<string, string>;
  contentHash?: string;
  editHash: string;
  createdAt: string;
  updatedAt: string;
}

interface PlaygroundLimits {
  maxBytes: number;
  maxFiles: number;
  ipWriteLimit: number;
  ipWindowSec: number;
  dailyWriteLimit: number;
  getCacheTtl: number;
  writesDisabled: boolean;
}

const DEFAULT_LIMITS: PlaygroundLimits = {
  maxBytes: 262_144, // 256 KB
  maxFiles: 40,
  ipWriteLimit: 10,
  ipWindowSec: 600, // 10 min
  dailyWriteLimit: 1000,
  getCacheTtl: 3600, // 1 hour
  writesDisabled: false,
};

const ID_ALPHABET = 'abcdefghijkmnopqrstuvwxyz23456789';

function parsePositiveInt(raw: string | undefined, fallback: number): number {
  const n = Number(raw);
  return Number.isFinite(n) && n >= 0 ? Math.floor(n) : fallback;
}

function readLimits(env: Env | undefined): PlaygroundLimits {
  return {
    maxBytes: parsePositiveInt(env?.PLAYGROUND_MAX_BYTES, DEFAULT_LIMITS.maxBytes),
    maxFiles: parsePositiveInt(env?.PLAYGROUND_MAX_FILES, DEFAULT_LIMITS.maxFiles),
    ipWriteLimit: parsePositiveInt(env?.PLAYGROUND_IP_WRITE_LIMIT, DEFAULT_LIMITS.ipWriteLimit),
    ipWindowSec: parsePositiveInt(env?.PLAYGROUND_IP_WINDOW_SEC, DEFAULT_LIMITS.ipWindowSec),
    dailyWriteLimit: parsePositiveInt(env?.PLAYGROUND_DAILY_WRITE_LIMIT, DEFAULT_LIMITS.dailyWriteLimit),
    getCacheTtl: parsePositiveInt(env?.PLAYGROUND_GET_CACHE_TTL, DEFAULT_LIMITS.getCacheTtl),
    writesDisabled: String(env?.PLAYGROUND_WRITES_DISABLED || '').toLowerCase() === 'true',
  };
}

function json(data: unknown, status = 200, extraHeaders?: Record<string, string>): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      'Content-Type': 'application/json; charset=utf-8',
      'Cache-Control': 'no-store',
      ...extraHeaders,
    },
  });
}

function randomToken(len: number): string {
  const bytes = new Uint8Array(len);
  crypto.getRandomValues(bytes);
  let out = '';
  for (let i = 0; i < len; i++) {
    out += ID_ALPHABET[bytes[i] % ID_ALPHABET.length];
  }
  return out;
}

async function sha256Hex(input: string): Promise<string> {
  const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(input));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('');
}

function sanitizeId(raw: unknown): string | null {
  const id = String(raw || '').trim().toLowerCase();
  return /^[a-z0-9_-]{4,32}$/.test(id) ? id : null;
}

function validateWorkspaceBody(
  body: WorkspaceRequestBody | null,
  maxFiles: number,
): { files: Record<string, string> } | string {
  if (!body || typeof body !== 'object') return 'Request body must be a JSON object.';
  if (!body.files || typeof body.files !== 'object' || Array.isArray(body.files)) {
    return 'Missing files map.';
  }
  const entries = Object.entries(body.files as Record<string, unknown>);
  if (entries.length === 0 || entries.length > maxFiles) {
    return `Workspace must contain between 1 and ${maxFiles} files.`;
  }
  for (const [k, v] of entries) {
    if (typeof k !== 'string' || !k.startsWith('/') || typeof v !== 'string') {
      return `Invalid file entry: ${k}`;
    }
  }
  return { files: body.files as Record<string, string> };
}

function canonicalFilesHash(files: Record<string, string>): Promise<string> {
  const sorted = Object.keys(files)
    .sort()
    .map((k) => [k, files[k]]);
  return sha256Hex(JSON.stringify(sorted));
}

function getEdgeCache(): Cache | null {
  try {
    return (globalThis as { caches?: { default?: Cache } }).caches?.default ?? null;
  } catch {
    return null;
  }
}

async function checkAndIncrementCounter(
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

export async function onRequest(context: PagesContext<Env>): Promise<Response> {
  const { request, env, params } = context;
  const bucket = env?.NGRS_PLAYGROUND_R2;
  if (!bucket) {
    return json(
      {
        error: 'R2 bucket binding NGRS_PLAYGROUND_R2 is not configured on this environment.',
        code: 'R2_NOT_CONFIGURED',
      },
      501,
    );
  }

  const limits = readLimits(env);
  const edgeCache = getEdgeCache();
  const idSegments = Array.isArray(params?.id) ? params.id : params?.id ? [params.id] : [];
  const rawId = idSegments[0];
  const method = request.method.toUpperCase();

  if (method === 'OPTIONS') {
    return new Response(null, { status: 204 });
  }

  if (method === 'GET') {
    const id = sanitizeId(rawId);
    if (!id) return json({ error: 'Invalid workspace id.' }, 400);

    const cacheKey = new Request(new URL(`/api/playground/${id}`, request.url).href, {
      method: 'GET',
    });
    if (edgeCache && limits.getCacheTtl > 0) {
      const hit = await edgeCache.match(cacheKey);
      if (hit) return hit;
    }

    const obj = await bucket.get(`workspaces/${id}.json`);
    if (!obj) return json({ error: 'Workspace not found.' }, 404);
    const data = await obj.json<WorkspaceRecord>();
    const { editHash: _omit, ...publicData } = data;
    const cacheHeader =
      limits.getCacheTtl > 0
        ? `public, max-age=60, s-maxage=${limits.getCacheTtl}`
        : 'no-store';
    const resp = json(publicData, 200, { 'Cache-Control': cacheHeader });
    if (edgeCache && limits.getCacheTtl > 0) {
      await edgeCache.put(cacheKey, resp.clone());
    }
    return resp;
  }

  if (method !== 'POST' && method !== 'PUT') {
    return json({ error: `Method ${method} not allowed.` }, 405);
  }

  if (limits.writesDisabled) {
    return json(
      {
        error: 'Playground cloud saves are temporarily in read-only mode.',
        code: 'PLAYGROUND_READ_ONLY',
      },
      503,
    );
  }

  const text = await request.text();
  if (text.length > limits.maxBytes) {
    return json(
      {
        error: `Workspace exceeds ${Math.round(limits.maxBytes / 1024)} KB limit.`,
        code: 'PAYLOAD_TOO_LARGE',
      },
      413,
    );
  }

  let body: WorkspaceRequestBody;
  try {
    body = JSON.parse(text) as WorkspaceRequestBody;
  } catch {
    return json({ error: 'Invalid JSON payload.' }, 400);
  }

  const validated = validateWorkspaceBody(body, limits.maxFiles);
  if (typeof validated === 'string') return json({ error: validated }, 400);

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

  const now = new Date().toISOString();
  const contentHash = await canonicalFilesHash(validated.files);

  if (method === 'POST') {
    const id = randomToken(8);
    const editToken = randomToken(32);
    const editHash = await sha256Hex(editToken);
    const record: WorkspaceRecord = {
      id,
      title: typeof body.title === 'string' ? body.title.slice(0, 80) : 'ngrs Playground',
      presetId: typeof body.presetId === 'string' ? body.presetId : 'multi-cmp',
      forkedFrom: typeof body.forkedFrom === 'string' ? body.forkedFrom : null,
      files: validated.files,
      contentHash,
      editHash,
      createdAt: now,
      updatedAt: now,
    };
    await bucket.put(`workspaces/${id}.json`, JSON.stringify(record), {
      httpMetadata: { contentType: 'application/json; charset=utf-8' },
    });
    return json({ id, editToken, url: `/playground?id=${id}` }, 201);
  }

  // PUT /api/playground/:id
  const id = sanitizeId(rawId);
  if (!id) return json({ error: 'Invalid workspace id.' }, 400);
  const token =
    request.headers.get('x-edit-token') ||
    request.headers.get('authorization')?.replace(/^Bearer\s+/i, '') ||
    '';
  if (!token) return json({ error: 'Missing edit token.' }, 401);

  const existingObj = await bucket.get(`workspaces/${id}.json`);
  if (!existingObj) return json({ error: 'Workspace not found.' }, 404);
  const existing = await existingObj.json<WorkspaceRecord>();
  const providedHash = await sha256Hex(token);
  if (providedHash !== existing.editHash) {
    return json({ error: 'Invalid edit token for this workspace. Fork to save your own copy.' }, 403);
  }

  if (existing.contentHash && existing.contentHash === contentHash) {
    return json({ id, updatedAt: existing.updatedAt, unchanged: true }, 200);
  }

  const updated: WorkspaceRecord = {
    ...existing,
    title: typeof body.title === 'string' ? body.title.slice(0, 80) : existing.title,
    presetId: typeof body.presetId === 'string' ? body.presetId : existing.presetId,
    files: validated.files,
    contentHash,
    updatedAt: now,
  };
  await bucket.put(`workspaces/${id}.json`, JSON.stringify(updated), {
    httpMetadata: { contentType: 'application/json; charset=utf-8' },
  });
  if (edgeCache) {
    await edgeCache.delete(new Request(`${origin}/api/playground/${id}`, { method: 'GET' }));
  }
  return json({ id, updatedAt: now }, 200);
}
