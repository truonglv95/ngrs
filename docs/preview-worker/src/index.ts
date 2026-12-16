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
    <a href="https://ngrs.dev/sandbox">Open ngrs Sandbox</a>
  </div>
</body>
</html>`;

function extractPreviewRoute(url: URL): { id: string; baseHref: string | null } | null {
  const pathMatch = /^\/p\/([a-z0-9_-]{4,32})(?:\/|$)/i.exec(url.pathname);
  if (pathMatch) {
    const id = pathMatch[1].toLowerCase();
    return { id, baseHref: `/p/${id}/` };
  }
  const hostMatch = /^p-([a-z0-9_-]{4,32})\./i.exec(url.hostname);
  if (hostMatch) {
    return { id: hostMatch[1].toLowerCase(), baseHref: null };
  }
  return null;
}

function injectBaseHref(html: string, baseHref: string | null): string {
  if (!baseHref) return html;
  if (/<base\s/i.test(html)) {
    return html.replace(/<base\s[^>]*>/i, `<base href="${baseHref}" />`);
  }
  return html.replace(/<head[^>]*>/i, (m) => `${m}\n  <base href="${baseHref}" />`);
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      return new Response('Method Not Allowed', { status: 405 });
    }

    const url = new URL(request.url);
    const route = extractPreviewRoute(url);
    if (!route) {
      if (url.hostname.endsWith('.workers.dev')) {
        if (url.pathname === '/' || url.pathname === '') {
          return Response.redirect('https://ngrs.dev/sandbox', 302);
        }
        return new Response(NOT_FOUND_HTML, {
          status: 404,
          headers: {
            'Content-Type': 'text/html; charset=utf-8',
            'Cache-Control': 'public, max-age=30',
          },
        });
      }
      // Pass through any non-preview subdomain on custom domain (e.g. www.ngrs.dev) to origin
      return fetch(request);
    }

    const { id, baseHref } = route;
    const cache = (globalThis as { caches?: { default?: Cache } }).caches?.default;
    const cacheKey = new Request(
      `https://${url.hostname}/__preview/${id}?base=${encodeURIComponent(baseHref || '/')}`,
      { method: 'GET' },
    );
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

    const rawHtml = await obj.text();
    const html = injectBaseHref(rawHtml, baseHref);
    const response = new Response(html, {
      status: 200,
      headers: {
        'Content-Type': 'text/html; charset=utf-8',
        'Cache-Control': 'public, max-age=10, s-maxage=15',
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
