interface R2ObjectBody {
  text(): Promise<string>;
}

interface R2Bucket {
  get(key: string): Promise<R2ObjectBody | null>;
}

interface Env {
  NGRS_PLAYGROUND_R2: R2Bucket;
}

const NOT_FOUND_HTML = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Preview Not Found — ngrs</title>
  <style>
    body { margin: 0; min-height: 100vh; display: grid; place-items: center; background: #0c0e14; color: #e2e8f0; font-family: system-ui, -apple-system, sans-serif; }
    .card { max-width: 440px; padding: 28px; border-radius: 14px; border: 1px solid #262c3d; background: #141824; text-align: center; }
    h1 { margin: 0 0 8px; font-size: 1.25rem; }
    p { margin: 0 0 18px; color: #94a3b8; font-size: 0.92rem; line-height: 1.5; }
    a { display: inline-block; padding: 9px 16px; border-radius: 8px; background: #ff7a18; color: #111; font-weight: 700; text-decoration: none; font-size: 0.9rem; }
  </style>
</head>
<body>
  <div class="card">
    <h1>Preview not found</h1>
    <p>This published playground snapshot does not exist or may have expired.</p>
    <a href="https://ngrs.dev/playground">Open ngrs Playground</a>
  </div>
</body>
</html>`;

function extractPreviewId(hostname: string): string | null {
  const match = /^p-([a-z0-9_-]{4,32})\./i.exec(hostname);
  return match ? match[1].toLowerCase() : null;
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      return new Response('Method Not Allowed', { status: 405 });
    }

    const url = new URL(request.url);
    const id = extractPreviewId(url.hostname);
    if (!id) {
      return new Response(NOT_FOUND_HTML, {
        status: 404,
        headers: { 'Content-Type': 'text/html; charset=utf-8' },
      });
    }

    const cache = (globalThis as { caches?: { default?: Cache } }).caches?.default;
    const cacheKey = new Request(`https://${url.hostname}/__preview/${id}`, { method: 'GET' });
    if (cache) {
      const hit = await cache.match(cacheKey);
      if (hit) return hit;
    }

    const obj = await env.NGRS_PLAYGROUND_R2.get(`previews/${id}.html`);
    if (!obj) {
      return new Response(NOT_FOUND_HTML, {
        status: 404,
        headers: {
          'Content-Type': 'text/html; charset=utf-8',
          'Cache-Control': 'public, max-age=30',
        },
      });
    }

    const html = await obj.text();
    const response = new Response(html, {
      status: 200,
      headers: {
        'Content-Type': 'text/html; charset=utf-8',
        'Cache-Control': 'public, max-age=60, s-maxage=300',
        'X-Content-Type-Options': 'nosniff',
        'Referrer-Policy': 'strict-origin-when-cross-origin',
      },
    });

    if (cache) {
      await cache.put(cacheKey, response.clone());
    }
    return response;
  },
};
