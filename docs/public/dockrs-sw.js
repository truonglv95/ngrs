
// dockrs-sw v3
const PREVIEW_PREFIX = '/__dockrs_preview__/';
const clientPortMap = new Map();
let hostClientId = null;
let reqSeq = 1;
const pendingRequests = new Map();

self.addEventListener('install', (event) => {
  self.skipWaiting();
});

self.addEventListener('activate', (event) => {
  event.waitUntil(self.clients.claim());
});

self.addEventListener('message', (event) => {
  const msg = event.data;
  if (!msg || typeof msg !== 'object') return;
  if (msg.type === 'SKIP_WAITING') {
    self.skipWaiting();
    return;
  }
  if (msg.type === 'dockrs-sw-init') {
    if (event.source && event.source.id) {
      hostClientId = event.source.id;
    }
    if (self.clients && typeof self.clients.claim === 'function') {
      event.waitUntil(
        self.clients.claim().then(() => {
          if (event.source && event.source.postMessage) {
            event.source.postMessage({ type: 'dockrs-sw-ready' });
          }
        }),
      );
      return;
    }
    if (event.source && event.source.postMessage) {
      event.source.postMessage({ type: 'dockrs-sw-ready' });
    }
  } else if (msg.type === 'sw-http-res' && msg.response) {
    const pending = pendingRequests.get(msg.response.requestId);
    if (pending) {
      pendingRequests.delete(msg.response.requestId);
      pending.resolve(msg.response);
    }
  }
});

function parsePortAndPath(url, referrer, clientId) {
  if (url.pathname.startsWith(PREVIEW_PREFIX)) {
    const rest = url.pathname.slice(PREVIEW_PREFIX.length);
    const slashIdx = rest.indexOf('/');
    const portStr = slashIdx === -1 ? rest : rest.slice(0, slashIdx);
    const port = parseInt(portStr, 10);
    if (!Number.isNaN(port) && port > 0) {
      const subPath = slashIdx === -1 ? '/' : rest.slice(slashIdx);
      return { port, targetUrl: subPath + url.search };
    }
  }

  // Check referrer for preview prefix (e.g. <script src="/src/main.tsx"> or fetch('/api/todos'))
  if (referrer) {
    try {
      const refUrl = new URL(referrer);
      if (refUrl.origin === self.location.origin && refUrl.pathname.startsWith(PREVIEW_PREFIX)) {
        const rest = refUrl.pathname.slice(PREVIEW_PREFIX.length);
        const slashIdx = rest.indexOf('/');
        const port = parseInt(slashIdx === -1 ? rest : rest.slice(0, slashIdx), 10);
        if (!Number.isNaN(port) && port > 0) {
          return { port, targetUrl: url.pathname + url.search };
        }
      }
    } catch {}
  }

  // Check tracked iframe clientId
  if (clientId && clientPortMap.has(clientId)) {
    return {
      port: clientPortMap.get(clientId),
      targetUrl: url.pathname + url.search,
    };
  }

  return null;
}

const WS_SHIM_SCRIPT = `<script>
(function() {
  if (window.__dockrs_ws_installed) return;
  window.__dockrs_ws_installed = true;
  // dockrs-sw v2
const PREVIEW_PREFIX = '/__dockrs_preview__/';
  const NativeWS = window.WebSocket;
  const sockets = new Map();
  let seq = 1;

  window.addEventListener('message', (ev) => {
    const msg = ev.data;
    if (!msg || msg.source !== 'dockrs-host-ws') return;
    const sock = sockets.get(msg.connId);
    if (!sock) return;
    if (msg.kind === 'message') {
      const event = new MessageEvent('message', { data: msg.data });
      if (sock.onmessage) sock.onmessage(event);
      sock.dispatchEvent(event);
    } else if (msg.kind === 'close') {
      sock.readyState = 3;
      const event = new CloseEvent('close', { code: msg.code || 1000, reason: msg.reason || '' });
      if (sock.onclose) sock.onclose(event);
      sock.dispatchEvent(event);
      sockets.delete(msg.connId);
    }
  });

  class DockrsWebSocket extends EventTarget {
    constructor(url, protocols) {
      super();
      const parsed = new URL(url, location.href);
      const queryPort = Number(parsed.searchParams.get('port'));
      const afterPrefix = location.pathname.split(PREVIEW_PREFIX)[1] || '';
      const pathPort = parseInt(afterPrefix.split('/')[0], 10) || 0;
      const port = queryPort || Number(parsed.port) || pathPort;

      const isLocal = parsed.hostname === location.hostname || parsed.hostname === 'localhost' || parsed.hostname === '127.0.0.1';
      if (!isLocal || !port) {
        return new NativeWS(url, protocols);
      }

      this.url = url;
      this.protocol = '';
      this.extensions = '';
      this.binaryType = 'blob';
      this.readyState = 0; // CONNECTING
      this.onopen = null;
      this.onmessage = null;
      this.onerror = null;
      this.onclose = null;
      this._port = port;
      this._connId = 'ws-' + Date.now() + '-' + (seq++);
      sockets.set(this._connId, this);

      window.parent.postMessage({
        source: 'dockrs-iframe-ws',
        connId: this._connId,
        port: this._port,
        kind: 'open',
        url: parsed.pathname + parsed.search
      }, '*');

      setTimeout(() => {
        if (this.readyState === 0) {
          this.readyState = 1;
          const ev = new Event('open');
          if (this.onopen) this.onopen(ev);
          this.dispatchEvent(ev);
        }
      }, 5);
    }

    send(data) {
      if (this.readyState !== 1) throw new Error('WebSocket is not open');
      window.parent.postMessage({
        source: 'dockrs-iframe-ws',
        connId: this._connId,
        port: this._port,
        kind: 'message',
        data
      }, '*');
    }

    close(code = 1000, reason = '') {
      if (this.readyState >= 2) return;
      this.readyState = 3;
      sockets.delete(this._connId);
      window.parent.postMessage({
        source: 'dockrs-iframe-ws',
        connId: this._connId,
        port: this._port,
        kind: 'close',
        code,
        reason
      }, '*');
    }
  }
  DockrsWebSocket.CONNECTING = 0;
  DockrsWebSocket.OPEN = 1;
  DockrsWebSocket.CLOSING = 2;
  DockrsWebSocket.CLOSED = 3;
  window.WebSocket = DockrsWebSocket;
})();
</script>`;

self.addEventListener('fetch', (event) => {
  const req = event.request;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;

  const routed = parsePortAndPath(url, req.referrer, event.clientId);
  if (!routed) return;

  if (req.mode === 'navigate' && event.resultingClientId) {
    clientPortMap.set(event.resultingClientId, routed.port);
  }

  event.respondWith((async () => {
    // Check availability of hostClient/windows before queueing pendingRequests
    if (!hostClientId) {
      const allWindows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
      if (allWindows.length === 0) {
        return new Response('Dockrs Virtual Network initializing... Please refresh preview.', {
          status: 503,
          headers: { 'Content-Type': 'text/plain; charset=utf-8' },
        });
      }
    }

    const requestId = 'sw-' + (reqSeq++);
    const headers = {};
    req.headers.forEach((v, k) => {
      headers[k] = v;
    });

    let body = null;
    if (req.method !== 'GET' && req.method !== 'HEAD') {
      const ab = await req.arrayBuffer();
      body = new Uint8Array(ab);
      if (!headers['content-length']) {
        headers['content-length'] = String(body.byteLength);
      }
    }

    const vresPromise = new Promise((resolve) => {
      pendingRequests.set(requestId, { resolve });
      setTimeout(() => {
        if (pendingRequests.has(requestId)) {
          pendingRequests.delete(requestId);
          resolve({
            status: 504,
            statusText: 'Gateway Timeout',
            headers: { 'content-type': 'text/plain; charset=utf-8' },
            body: new TextEncoder().encode('Dockrs container server timed out on port ' + routed.port),
          });
        }
      }, 15000);
    });

    let hostClient = hostClientId ? await self.clients.get(hostClientId) : null;
    const swReqPayload = {
      type: 'sw-http-req',
      request: {
        requestId,
        port: routed.port,
        method: req.method,
        url: routed.targetUrl,
        headers,
        body,
      },
    };
    if (hostClient) {
      hostClient.postMessage(swReqPayload);
    } else {
      const allWindows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
      const sandboxClients = allWindows.filter((c) => c.url.includes('/sandbox'));
      const targets =
        sandboxClients.length > 0
          ? sandboxClients
          : allWindows.filter((c) => !c.url.includes(PREVIEW_PREFIX));
      if (targets.length === 0) {
        pendingRequests.delete(requestId);
        return new Response('Dockrs Virtual Network initializing... Please refresh preview.', {
          status: 503,
          headers: { 'Content-Type': 'text/plain; charset=utf-8' },
        });
      }
      for (const target of targets) {
        target.postMessage(swReqPayload);
      }
    }

    const vres = await vresPromise;
    const resHeaders = new Headers();
    for (const [k, v] of Object.entries(vres.headers || {})) {
      if (k.toLowerCase() === 'content-length') continue;
      if (Array.isArray(v)) v.forEach((item) => resHeaders.append(k, item));
      else resHeaders.set(k, String(v));
    }
    // Ensure COOP/COEP/CORP compatibility inside isolated preview iframe
    resHeaders.set('Cross-Origin-Opener-Policy', 'same-origin');
    resHeaders.set('Cross-Origin-Embedder-Policy', 'credentialless');
    resHeaders.set('Cross-Origin-Resource-Policy', 'same-origin');

    let outBody = vres.body;
    const ct = (resHeaders.get('content-type') || '').toLowerCase();
    const csp = (resHeaders.get('content-security-policy') || '').toLowerCase();
    if (ct.includes('text/html') && outBody && !csp.includes("default-src 'none'")) {
      let html = new TextDecoder().decode(outBody);
      if (html.includes('<head>')) {
        html = html.replace('<head>', '<head>' + WS_SHIM_SCRIPT);
      } else {
        html = WS_SHIM_SCRIPT + html;
      }
      outBody = new TextEncoder().encode(html);
    }

    return new Response(outBody, {
      status: vres.status || 200,
      statusText: vres.statusText || 'OK',
      headers: resHeaders,
    });
  })());
});
