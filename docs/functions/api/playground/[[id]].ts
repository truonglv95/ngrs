/**
 * Cloudflare Pages Function backed by R2 (`NGRS_PLAYGROUND_R2`) for saving,
 * loading, updating, and forking `/playground` workspaces.
 *
 * All resource limits can be configured in `docs/wrangler.toml` (`[vars]`)
 * or overridden live in Cloudflare Dashboard -> Pages -> Settings -> Environment variables.
 */

import {
  Env,
  PagesContext,
  enforceWriteRateLimits,
  getEdgeCache,
  json,
  randomToken,
  readLimits,
  sanitizeId,
  sha256Hex,
} from '../_shared';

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

  const rlErr = await enforceWriteRateLimits(request, edgeCache, limits);
  if (rlErr) return rlErr;
  const origin = new URL(request.url).origin;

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

  const [existingObj, previewMetaObj] = await Promise.all([
    bucket.get(`workspaces/${id}.json`),
    bucket.get(`previews/${id}.meta.json`),
  ]);
  const existing = existingObj ? await existingObj.json<WorkspaceRecord>() : null;
  const previewMeta = !existing && previewMetaObj ? await previewMetaObj.json<{ editHash?: string; createdAt?: string }>() : null;
  const ownerHash = existing?.editHash || previewMeta?.editHash;
  if (!ownerHash) return json({ error: 'Workspace not found.' }, 404);

  const providedHash = await sha256Hex(token);
  if (providedHash !== ownerHash) {
    return json({ error: 'Invalid edit token for this workspace. Fork to save your own copy.' }, 403);
  }

  if (existing?.contentHash && existing.contentHash === contentHash) {
    return json({ id, updatedAt: existing.updatedAt, unchanged: true }, 200);
  }

  const updated: WorkspaceRecord = {
    id,
    title: typeof body.title === 'string' ? body.title.slice(0, 80) : existing?.title || 'ngrs Playground',
    presetId: typeof body.presetId === 'string' ? body.presetId : existing?.presetId || 'sandbox-angular',
    forkedFrom: existing?.forkedFrom ?? (typeof body.forkedFrom === 'string' ? body.forkedFrom : null),
    files: validated.files,
    contentHash,
    editHash: ownerHash,
    createdAt: existing?.createdAt || previewMeta?.createdAt || now,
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
