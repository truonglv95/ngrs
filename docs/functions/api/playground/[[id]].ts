/**
 * Cloudflare Pages Function backed by R2 (`NGRS_PLAYGROUND_R2`) for saving,
 * loading, updating, and forking `/playground` workspaces.
 *
 * Routes:
 *   GET  /api/playground/:id  -> fetch workspace JSON from R2
 *   POST /api/playground      -> create/fork workspace in R2, returns { id, editToken }
 *   PUT  /api/playground/:id  -> update existing workspace (requires x-edit-token)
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
  editHash: string;
  createdAt: string;
  updatedAt: string;
}

const MAX_PAYLOAD_BYTES = 2 * 1024 * 1024;
const ID_ALPHABET = 'abcdefghijkmnopqrstuvwxyz23456789';

function json(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      'Content-Type': 'application/json; charset=utf-8',
      'Cache-Control': status === 200 ? 'public, max-age=10' : 'no-store',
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
): { files: Record<string, string> } | string {
  if (!body || typeof body !== 'object') return 'Request body must be a JSON object.';
  if (!body.files || typeof body.files !== 'object' || Array.isArray(body.files)) {
    return 'Missing files map.';
  }
  const entries = Object.entries(body.files as Record<string, unknown>);
  if (entries.length === 0 || entries.length > 200) {
    return 'Workspace must contain between 1 and 200 files.';
  }
  for (const [k, v] of entries) {
    if (typeof k !== 'string' || !k.startsWith('/') || typeof v !== 'string') {
      return `Invalid file entry: ${k}`;
    }
  }
  return { files: body.files as Record<string, string> };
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

  const idSegments = Array.isArray(params?.id) ? params.id : params?.id ? [params.id] : [];
  const rawId = idSegments[0];
  const method = request.method.toUpperCase();

  if (method === 'OPTIONS') {
    return new Response(null, { status: 204 });
  }

  if (method === 'GET') {
    const id = sanitizeId(rawId);
    if (!id) return json({ error: 'Invalid workspace id.' }, 400);
    const obj = await bucket.get(`workspaces/${id}.json`);
    if (!obj) return json({ error: 'Workspace not found.' }, 404);
    const data = await obj.json<WorkspaceRecord>();
    const { editHash: _omit, ...publicData } = data;
    return json(publicData, 200);
  }

  const text = await request.text();
  if (text.length > MAX_PAYLOAD_BYTES) {
    return json({ error: 'Workspace exceeds 2 MB limit.' }, 413);
  }

  let body: WorkspaceRequestBody;
  try {
    body = JSON.parse(text) as WorkspaceRequestBody;
  } catch {
    return json({ error: 'Invalid JSON payload.' }, 400);
  }

  const validated = validateWorkspaceBody(body);
  if (typeof validated === 'string') return json({ error: validated }, 400);

  const now = new Date().toISOString();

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
      editHash,
      createdAt: now,
      updatedAt: now,
    };
    await bucket.put(`workspaces/${id}.json`, JSON.stringify(record), {
      httpMetadata: { contentType: 'application/json; charset=utf-8' },
    });
    return json({ id, editToken, url: `/playground?id=${id}` }, 201);
  }

  if (method === 'PUT') {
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

    const updated: WorkspaceRecord = {
      ...existing,
      title: typeof body.title === 'string' ? body.title.slice(0, 80) : existing.title,
      presetId: typeof body.presetId === 'string' ? body.presetId : existing.presetId,
      files: validated.files,
      updatedAt: now,
    };
    await bucket.put(`workspaces/${id}.json`, JSON.stringify(updated), {
      httpMetadata: { contentType: 'application/json; charset=utf-8' },
    });
    return json({ id, updatedAt: now }, 200);
  }

  return json({ error: `Method ${method} not allowed.` }, 405);
}
