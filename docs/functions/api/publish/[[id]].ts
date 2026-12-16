/**
 * Cloudflare Pages Function backed by R2 (`NGRS_PLAYGROUND_R2`) for publishing
 * pre-compiled Playground HTML snapshots served at
 * `https://ngrs-preview.anhtruonglavm2.workers.dev/p/<id>`.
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

interface PublishRequestBody {
  html?: unknown;
  title?: unknown;
}

interface PreviewMetaRecord {
  id: string;
  editHash: string;
  title: string;
  contentHash: string;
  createdAt: string;
  updatedAt: string;
}

function previewUrlForId(id: string, env: Env | undefined, fallbackOrigin: string): string {
  if (fallbackOrigin.includes('localhost') || fallbackOrigin.includes('127.0.0.1')) {
    return `${fallbackOrigin}/api/publish/${id}`;
  }
  const baseUrl = (
    env?.PLAYGROUND_PREVIEW_BASE_URL || 'https://ngrs-preview.anhtruonglavm2.workers.dev/p'
  )
    .trim()
    .replace(/\/+$/, '');
  const previewUrl = `${baseUrl}/${id}`;
  return previewUrl;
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

  // Allow direct preview fetch in local Wrangler dev via GET /api/publish/:id
  if (method === 'GET') {
    const id = sanitizeId(rawId);
    if (!id) return json({ error: 'Invalid preview id.' }, 400);
    const obj = await bucket.get(`previews/${id}.html`);
    if (!obj) return new Response('Preview not found.', { status: 404 });
    let html = await obj.text();
    if (!/<base\s/i.test(html)) {
      html = html.replace(/<head[^>]*>/i, (m) => `${m}\n  <base href="/api/publish/${id}/" />`);
    }
    return new Response(html, {
      status: 200,
      headers: {
        'Content-Type': 'text/html; charset=utf-8',
        'Cache-Control': 'public, max-age=60, s-maxage=300',
      },
    });
  }

  if (method !== 'POST' && method !== 'PUT') {
    return json({ error: `Method ${method} not allowed.` }, 405);
  }

  if (limits.writesDisabled) {
    return json(
      {
        error: 'Playground publishing is temporarily in read-only mode.',
        code: 'PLAYGROUND_READ_ONLY',
      },
      503,
    );
  }

  const text = await request.text();
  if (text.length > limits.previewMaxBytes) {
    return json(
      {
        error: `Published preview exceeds ${Math.round(limits.previewMaxBytes / 1024)} KB limit.`,
        code: 'PAYLOAD_TOO_LARGE',
      },
      413,
    );
  }

  let body: PublishRequestBody;
  try {
    body = JSON.parse(text) as PublishRequestBody;
  } catch {
    return json({ error: 'Invalid JSON payload.' }, 400);
  }

  if (typeof body?.html !== 'string' || body.html.length < 32 || !/<html/i.test(body.html)) {
    return json({ error: 'Invalid pre-compiled HTML payload.' }, 400);
  }

  const rlErr = await enforceWriteRateLimits(request, edgeCache, limits);
  if (rlErr) return rlErr;

  const origin = new URL(request.url).origin;
  const now = new Date().toISOString();
  const contentHash = await sha256Hex(body.html);
  const title = typeof body.title === 'string' ? body.title.slice(0, 80) : 'ngrs App';

  if (method === 'POST') {
    const id = randomToken(8);
    const editToken = randomToken(32);
    const editHash = await sha256Hex(editToken);
    const meta: PreviewMetaRecord = {
      id,
      editHash,
      title,
      contentHash,
      createdAt: now,
      updatedAt: now,
    };
    await Promise.all([
      bucket.put(`previews/${id}.html`, body.html, {
        httpMetadata: {
          contentType: 'text/html; charset=utf-8',
          cacheControl: 'public, max-age=60, s-maxage=300',
        },
      }),
      bucket.put(`previews/${id}.meta.json`, JSON.stringify(meta), {
        httpMetadata: { contentType: 'application/json; charset=utf-8' },
      }),
    ]);
    return json(
      {
        id,
        editToken,
        previewUrl: previewUrlForId(id, env, origin),
      },
      201,
    );
  }

  // PUT /api/publish/:id
  const id = sanitizeId(rawId);
  if (!id) return json({ error: 'Invalid preview id.' }, 400);
  const token =
    request.headers.get('x-edit-token') ||
    request.headers.get('authorization')?.replace(/^Bearer\s+/i, '') ||
    '';
  if (!token) return json({ error: 'Missing edit token.' }, 401);

  const providedHash = await sha256Hex(token);
  const [metaObj, wsObj] = await Promise.all([
    bucket.get(`previews/${id}.meta.json`),
    bucket.get(`workspaces/${id}.json`),
  ]);

  let existingMeta: PreviewMetaRecord | null = metaObj ? await metaObj.json<PreviewMetaRecord>() : null;
  let ownerHash = existingMeta?.editHash;
  if (!ownerHash && wsObj) {
    const ws = await wsObj.json<{ editHash?: string }>();
    ownerHash = ws?.editHash;
  }

  if (!ownerHash) {
    return json({ error: 'Preview or workspace not found.' }, 404);
  }
  if (providedHash !== ownerHash) {
    return json({ error: 'Invalid edit token for this preview.' }, 403);
  }

  if (existingMeta?.contentHash === contentHash) {
    return json(
      {
        id,
        updatedAt: existingMeta.updatedAt,
        unchanged: true,
        previewUrl: previewUrlForId(id, env, origin),
      },
      200,
    );
  }

  const nextMeta: PreviewMetaRecord = {
    id,
    editHash: ownerHash,
    title,
    contentHash,
    createdAt: existingMeta?.createdAt || now,
    updatedAt: now,
  };
  await Promise.all([
    bucket.put(`previews/${id}.html`, body.html, {
      httpMetadata: {
        contentType: 'text/html; charset=utf-8',
        cacheControl: 'public, max-age=60, s-maxage=300',
      },
    }),
    bucket.put(`previews/${id}.meta.json`, JSON.stringify(nextMeta), {
      httpMetadata: { contentType: 'application/json; charset=utf-8' },
    }),
  ]);

  return json(
    {
      id,
      updatedAt: now,
      previewUrl: previewUrlForId(id, env, origin),
    },
    200,
  );
}
