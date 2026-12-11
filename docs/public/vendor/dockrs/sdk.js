var l="/__dockrs_preview__/";function g(){return`
const PREVIEW_PREFIX = '${l}';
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
  if (msg.type === 'dockrs-sw-init') {
    if (event.source && event.source.id) {
      hostClientId = event.source.id;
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

const WS_SHIM_SCRIPT = \`<script>
(function() {
  if (window.__dockrs_ws_installed) return;
  window.__dockrs_ws_installed = true;
  const PREVIEW_PREFIX = '${l}';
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
<\/script>\`;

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
    let hostClient = hostClientId ? await self.clients.get(hostClientId) : null;
    if (!hostClient) {
      const allWindows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
      hostClient = allWindows.find((c) => !c.url.includes(PREVIEW_PREFIX)) || allWindows[0] || null;
    }
    if (!hostClient) {
      return new Response('Dockrs Virtual Network initializing... Please refresh preview.', {
        status: 503,
        headers: { 'Content-Type': 'text/plain; charset=utf-8' },
      });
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

    hostClient.postMessage({
      type: 'sw-http-req',
      request: {
        requestId,
        port: routed.port,
        method: req.method,
        url: routed.targetUrl,
        headers,
        body,
      },
    });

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
`}var f=new TextEncoder,k=new TextDecoder;function a(c,t){return t.startsWith("/")?t:!t||t==="."?c:`${c.replace(/\/$/,"")}/${t}`}var p=class c{static instancePromise=null;workdir;worker;reqSeq=1;spawnSeq=1;pendingRpcs=new Map;activeSpawns=new Map;serverReadyListeners=new Set;portListeners=new Set;fsListeners=new Set;wsConnWindows=new Map;fs={readFile:async(t,r="utf-8")=>this.rpc("kernel-fs-op",{op:"readFile",args:{path:a(this.workdir,t),encoding:r?"utf8":null}}),writeFile:async(t,r)=>{await this.rpc("kernel-fs-op",{op:"writeFile",args:{path:a(this.workdir,t),data:r}})},readdir:async(t=".")=>this.rpc("kernel-fs-op",{op:"readdir",args:{path:a(this.workdir,t)}}),mkdir:async(t,r)=>{await this.rpc("kernel-fs-op",{op:"mkdir",args:{path:a(this.workdir,t),recursive:!!r?.recursive}})},rm:async(t,r)=>{await this.rpc("kernel-fs-op",{op:"rm",args:{path:a(this.workdir,t),recursive:!!r?.recursive,force:!!r?.force}})},rename:async(t,r)=>{await this.rpc("kernel-fs-op",{op:"rename",args:{oldPath:a(this.workdir,t),newPath:a(this.workdir,r)}})},stat:async t=>this.rpc("kernel-fs-op",{op:"stat",args:{path:a(this.workdir,t)}})};constructor(t,r){this.workdir=t,this.worker=r,this.worker.onmessage=n=>{let e=n.data;if(!(!e||typeof e!="object"))switch(e.type){case"kernel-ready":case"kernel-rpc-ok":{let s=this.pendingRpcs.get(e.reqId);s&&(this.pendingRpcs.delete(e.reqId),s.resolve(e.result));break}case"kernel-rpc-err":{let s=this.pendingRpcs.get(e.reqId);s&&(this.pendingRpcs.delete(e.reqId),s.reject(new Error(e.error)));break}case"kernel-spawn-output":{let s=this.activeSpawns.get(e.spawnId);s&&s.onOutput(k.decode(e.data,{stream:!0}));break}case"kernel-spawn-exit":{let s=this.activeSpawns.get(e.spawnId);s&&(this.activeSpawns.delete(e.spawnId),s.onExit(e.exitCode??0));break}case"kernel-server-ready":{let s=e.port,o=this.getPreviewUrl(s);for(let d of this.serverReadyListeners)d(s,o);for(let d of this.portListeners)d(s,"open",o);break}case"kernel-port-close":{let s=e.port,o=this.getPreviewUrl(s);for(let d of this.portListeners)d(s,"close",o);break}case"kernel-fs-events":{let s=e.events;for(let o of this.fsListeners)o(s);break}case"kernel-sw-http-res":{let s=navigator.serviceWorker?.controller||this.swTarget;if(s)s.postMessage({type:"sw-http-res",response:e.response});else navigator.serviceWorker?.ready?.then(o=>o.active?.postMessage({type:"sw-http-res",response:e.response}));break}case"kernel-ws-out":{let s=e.event,o=this.wsConnWindows.get(s.connId);o&&(o.postMessage({source:"dockrs-host-ws",...s},"*"),s.kind==="close"&&this.wsConnWindows.delete(s.connId));break}}},typeof window<"u"&&window.addEventListener("message",n=>{let e=n.data;!e||e.source!=="dockrs-iframe-ws"||(e.kind==="open"&&n.source?this.wsConnWindows.set(e.connId,n.source):e.kind==="close"&&this.wsConnWindows.delete(e.connId),this.worker.postMessage({type:"kernel-ws-in",event:{connId:e.connId,port:e.port,kind:e.kind,url:e.url,data:e.data,code:e.code,reason:e.reason}}))})}static async boot(t){return c.instancePromise||(c.instancePromise=(async()=>{if(typeof SharedArrayBuffer>"u")throw new Error("SharedArrayBuffer is unavailable. Ensure Cross-Origin-Opener-Policy: same-origin and Cross-Origin-Embedder-Policy: credentialless (or require-corp) headers are configured.");let r=`/home/${t?.workdirName||"project"}`,n=new Worker(new URL("./kernel.worker.js?v=2",import.meta.url),{type:"module",name:"dockrs-kernel"}),e=new c(r,n);return await e.rpc("kernel-init",{}),await e.connectServiceWorker(t?.serviceWorkerUrl||"/dockrs-sw.js"),e})()),c.instancePromise}async connectServiceWorker(t){if(typeof navigator>"u"||!("serviceWorker"in navigator))return;let r=await navigator.serviceWorker.register(t,{scope:"/"});await navigator.serviceWorker.ready;let n=r.active||r.waiting||r.installing||navigator.serviceWorker.controller;if(!n)return;n.state!=="activated"&&await new Promise(s=>{let o=()=>{n.state==="activated"&&(n.removeEventListener("statechange",o),s())};n.addEventListener("statechange",o)});let e=s=>{s.postMessage({type:"dockrs-sw-init"})};this.swTarget=r.active||n,navigator.serviceWorker.addEventListener("message",s=>{let o=s.data;o&&o.type==="sw-http-req"&&this.worker.postMessage({type:"kernel-sw-http-req",request:o.request})}),e(r.active||n),navigator.serviceWorker.addEventListener("controllerchange",()=>{navigator.serviceWorker.controller&&(this.swTarget=navigator.serviceWorker.controller,e(navigator.serviceWorker.controller))})}getPreviewUrl(t,r="/"){let n=r.startsWith("/")?r:`/${r}`;return`${window.location.origin}${l}${t}${n}`}async mount(t,r=this.workdir){await this.rpc("kernel-mount",{baseDir:r,treeJson:JSON.stringify(t)})}async exportTree(t=this.workdir,r=!0){return this.rpc("kernel-export",{baseDir:t,skipNodeModules:r})}async spawn(t,r=[],n){let e=this.spawnSeq++,s,o=new ReadableStream({start(i){s=i}}),d,u=new Promise(i=>{d=i});this.activeSpawns.set(e,{onOutput:i=>{try{s.enqueue(i)}catch{}},onExit:i=>{try{s.close()}catch{}d(i)}});let h=this.worker,w=new WritableStream({write(i){h.postMessage({type:"kernel-spawn-stdin",spawnId:e,data:f.encode(i)})}}),{pid:v}=await this.rpc("kernel-spawn",{spawnId:e,command:t,args:r,cwd:n?.cwd?a(this.workdir,n.cwd):this.workdir,env:n?.env||{}});return{pid:v,output:o,input:w,exit:u,kill:(i="SIGINT")=>{this.worker.postMessage({type:"kernel-spawn-kill",spawnId:e,signal:i})}}}on(t,r){return t==="server-ready"?(this.serverReadyListeners.add(r),()=>this.serverReadyListeners.delete(r)):t==="port"?(this.portListeners.add(r),()=>this.portListeners.delete(r)):t==="fs-change"?(this.fsListeners.add(r),()=>this.fsListeners.delete(r)):()=>{}}rpc(t,r){let n=this.reqSeq++;return new Promise((e,s)=>{this.pendingRpcs.set(n,{resolve:e,reject:s}),this.worker.postMessage({...r,type:t,reqId:n})})}};export{p as DockrsContainer,l as PREVIEW_PREFIX,g as buildServiceWorkerSource};
