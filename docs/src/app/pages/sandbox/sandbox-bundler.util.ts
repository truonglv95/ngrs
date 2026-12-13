export interface SandboxTreeNode {
  path: string;
  name: string;
  depth: number;
  isDir: boolean;
}

export const BASE_ANGULAR_VENDOR_FILES: Record<string, string> = {
  '@angular/core': 'core.mjs',
  '@angular/common': 'common.mjs',
  '@angular/common/http': 'common-http.mjs',
  '@angular/router': 'router.mjs',
  '@angular/forms': 'forms.mjs',
  '@angular/platform-browser': 'platform-browser.mjs',
  rxjs: 'rxjs.mjs',
  'rxjs/operators': 'rxjs-operators.mjs',
  tslib: 'tslib.mjs',
};

export function buildExplorerTreeNodes(
  files: Record<string, string>,
  nodeModulesFiles: Record<string, string>,
  folders: string[],
  collapsedDirs: Set<string>,
  expandedNmDirs: Set<string>,
): SandboxTreeNode[] {
  const allSources = { ...nodeModulesFiles, ...files };
  const dirSet = new Set<string>(folders);
  for (const p of Object.keys(allSources)) {
    const segs = p.split('/').filter(Boolean);
    let acc = '';
    for (let i = 0; i < segs.length - 1; i++) {
      acc += '/' + segs[i];
      dirSet.add(acc);
    }
  }
  const allDirs = [...dirSet].sort();
  const allFiles = Object.keys(allSources).sort();
  const out: SandboxTreeNode[] = [];
  const visit = (parentDir: string, depth: number) => {
    const prefix = parentDir === '' ? '/' : `${parentDir}/`;
    const childDirs = allDirs.filter(
      (d) => d.startsWith(prefix) && !d.slice(prefix.length).includes('/'),
    );
    for (const d of childDirs) {
      out.push({ path: d, name: d.slice(prefix.length), depth, isDir: true });
      const isNm = d === '/node_modules' || d.startsWith('/node_modules/');
      const isOpen = isNm ? expandedNmDirs.has(d) : !collapsedDirs.has(d);
      if (isOpen) visit(d, depth + 1);
    }
    const childFiles = allFiles.filter(
      (f) => f.startsWith(prefix) && !f.slice(prefix.length).includes('/'),
    );
    for (const f of childFiles) {
      out.push({ path: f, name: f.slice(prefix.length), depth, isDir: false });
    }
  };
  visit('', 0);
  return out;
}

export function resolveVirtualModulePath(fromJsPath: string, rel: string): string {
  const withExt = /\.(mjs|js|cjs)$/.test(rel) ? rel : rel + '.js';
  const baseDir = fromJsPath.slice(0, Math.max(0, fromJsPath.lastIndexOf('/')));
  const stack = baseDir.split('/').filter(Boolean);
  for (const seg of withExt.split('/')) {
    if (!seg || seg === '.') continue;
    if (seg === '..') stack.pop();
    else stack.push(seg);
  }
  return '/' + stack.join('/');
}

export function rewriteSandboxJs(
  jsPath: string,
  code: string,
  serverUrl: string | null,
  forBlob = false,
): string {
  const baseUrl = (
    serverUrl || `${globalThis.location?.origin ?? ''}/__dockrs_preview__/3000/`
  ).replace(/\/+$/, '');
  const withImports = code.replace(
    /(from\s+|import\s*\(\s*)(['"])(\.[^'"]+)\2/g,
    (_m, pfx, q, rel) => {
      if (forBlob) {
        const abs = resolveVirtualModulePath(jsPath, rel);
        return `${pfx}${q}${baseUrl}${abs}${q}`;
      }
      return `${pfx}${q}${rel.endsWith('.js') ? rel : rel + '.js'}${q}`;
    },
  );
  return withImports
    .replace(/\bimport\.meta\.hot\b/g, 'globalThis.__ngrsHot')
    .replace(
      /[A-Za-z0-9_$]+\.ɵɵgetReplaceMetadataURL\(([^)]+)\)/g,
      'globalThis.__ngrsGetHmrUrl($1)',
    );
}

export function resolveGlobalCssViaWasm(
  wasmMod: any,
  files: Record<string, string>,
  nodeModulesFiles: Record<string, string>,
  compiledStyles: Record<string, string>,
): string {
  if (wasmMod?.resolve_global_styles) {
    try {
      return wasmMod.resolve_global_styles(
        JSON.stringify(files),
        JSON.stringify(nodeModulesFiles),
        JSON.stringify(compiledStyles),
      );
    } catch {}
  }
  return Object.values(compiledStyles).filter(Boolean).join('\n');
}

export async function loadBaseVendorMap(
  vendorCache: Map<string, string>,
): Promise<{ vendorMap: Record<string, string>; vendorJson: Record<string, string> }> {
  const vendorMap = { ...BASE_ANGULAR_VENDOR_FILES };
  const vendorJson: Record<string, string> = {};
  await Promise.all(
    Object.entries(vendorMap).map(async ([spec, fileName]) => {
      let code = vendorCache.get(fileName);
      if (code === undefined) {
        const resp = await fetch(`/vendor/angular/${fileName}`);
        code = resp.ok ? await resp.text() : '';
        if (code && spec === '@angular/core') {
          if (!code.includes(' as Service')) {
            code = code.replace(/([A-Za-z0-9_$]+) as Injectable\b/, '$1 as Injectable,$1 as Service');
          }
          if (!code.includes('ɵɵdefineService')) {
            code +=
              '\nexport function ɵɵdefineService(e){return{token:e.token,providedIn:e.autoProvided===!1?null:e.providedIn||"root",factory:e.factory,value:void 0};}\n';
          }
        }
        if (code) vendorCache.set(fileName, code);
      }
      if (code) vendorJson[spec] = code;
    }),
  );
  return { vendorMap, vendorJson };
}

export async function collectLinkedExternalModules(opts: {
  wasmMod: any;
  files: Record<string, string>;
  nodeModulesFiles: Record<string, string>;
  linkedPkgCache: Map<string, string>;
  knownVendorMap: Record<string, string>;
  emittedJs?: Record<string, string>;
}): Promise<{ linkedInline: Record<string, string>; externalUrls: Record<string, string> }> {
  const { wasmMod, files, nodeModulesFiles: nm, linkedPkgCache, knownVendorMap, emittedJs } = opts;
  const linkedInline: Record<string, string> = {};
  const externalUrls: Record<string, string> = {};
  try {
    const pkg = JSON.parse(files['/package.json'] || '{}');
    const deps: Record<string, string> = { ...(pkg.dependencies ?? {}) };
    const externals =
      'external=@angular/core,@angular/common,@angular/common/http,@angular/forms,@angular/router,@angular/platform-browser,@angular/cdk,@angular/material,rxjs,tslib';
    const toEsmUrl = (spec: string) => {
      const m = spec.match(/^(@[^/]+\/[^/]+|[^/]+)(?:\/(.*))?$/);
      if (!m) return null;
      const root = m[1];
      const sub = m[2] ? `/${m[2]}` : '';
      const ver = (deps[root] || '').replace(/^[\^~>=<\s]+/, '');
      return `https://esm.sh/${root}${ver ? '@' + ver : ''}${sub}?${externals}`;
    };

    const queue: string[] = [];
    const visited = new Set<string>();
    const sourceEntries = emittedJs ? Object.entries(emittedJs) : Object.entries(files);
    for (const [p, content] of sourceEntries) {
      if (!p.endsWith('.ts') && !p.endsWith('.mts') && !p.endsWith('.js') && !p.endsWith('.mjs')) {
        continue;
      }
      const re = /(?:from\s+|import\s*\(\s*|import\s+)['"]([^'"./][^'"]*)['"]/g;
      let match: RegExpExecArray | null;
      while ((match = re.exec(content)) !== null) {
        const spec = match[1];
        if (spec.includes('$') || spec.includes(' ') || spec.includes('*')) continue;
        if (!(spec in knownVendorMap) && !visited.has(spec)) {
          visited.add(spec);
          queue.push(spec);
        }
      }
    }

    const resolveNmVfsJs = (spec: string): string | null => {
      if (spec.startsWith('__ngrs_nm__/')) {
        const p = '/' + spec.slice('__ngrs_nm__/'.length);
        return p in nm ? p : null;
      }
      const m = spec.match(/^(@[^/]+\/[^/]+|[^/]+)(?:\/(.*))?$/);
      if (!m) return null;
      const root = m[1];
      const sub = m[2] ? `./${m[2]}` : '.';
      const pkgRaw = nm[`/node_modules/${root}/package.json`];
      if (!pkgRaw) return null;
      try {
        const pj = JSON.parse(pkgRaw);
        let rel: string | undefined;
        const exp = pj?.exports?.[sub];
        if (typeof exp === 'string') rel = exp;
        else if (exp && typeof exp === 'object') {
          rel = exp.default || exp.import || exp.module || exp.esm2022;
          if (rel && typeof rel === 'object') rel = (rel as any).default || (rel as any).import;
        }
        if (!rel && sub === '.') {
          rel =
            pj?.fesm2022 ||
            pj?.module ||
            pj?.esm2022 ||
            (pj?.type === 'module' ? pj?.main : undefined);
        }
        if (typeof rel === 'string') {
          const full = `/node_modules/${root}/${rel.replace(/^\.\//, '')}`;
          if (full in nm) return full;
        }
      } catch {}
      return null;
    };

    const enqueueCodeDeps = (code: string) => {
      const depRe = /(?:from\s+|import\s*\(\s*|import\s+)['"]([^'"./][^'"]*)['"]/g;
      let dm: RegExpExecArray | null;
      while ((dm = depRe.exec(code)) !== null) {
        const dep = dm[1];
        if (dep.includes('$') || dep.includes(' ') || dep.includes('*')) continue;
        if (!(dep in knownVendorMap) && !visited.has(dep)) {
          visited.add(dep);
          queue.push(dep);
        }
      }
    };

    const resolveAndLinkSpec = async (spec: string) => {
      const localVfs = resolveNmVfsJs(spec);
      if (localVfs) {
        let code = nm[localVfs];
        if (code && !/\brequire\s*\(|\bmodule\.exports\b/.test(code)) {
          if (wasmMod?.link_angular_js) {
            const linkRes = JSON.parse(wasmMod.link_angular_js(localVfs, code));
            if (linkRes?.linked && typeof linkRes.code === 'string') code = linkRes.code;
          }
          const fixed = code.replace(
            /(from\s+|import\s*\(\s*|import\s+)(['"])(\.[^'"]+)\2/g,
            (_m, pfx, q, rel) => {
              const targetVfs = resolveVirtualModulePath(localVfs, rel);
              const subSpec = `__ngrs_nm__${targetVfs}`;
              if (!visited.has(subSpec)) {
                visited.add(subSpec);
                queue.push(subSpec);
              }
              return `${pfx}${q}${subSpec}${q}`;
            },
          );
          linkedInline[spec] = fixed;
          enqueueCodeDeps(fixed);
          return;
        }
      }

      const esmUrl = toEsmUrl(spec);
      if (!esmUrl) return;
      const cached = linkedPkgCache.get(esmUrl);
      if (cached !== undefined) {
        if (cached.startsWith('http')) externalUrls[spec] = cached;
        else {
          linkedInline[spec] = cached;
          enqueueCodeDeps(cached);
        }
        return;
      }
      try {
        const resp = await fetch(esmUrl);
        if (!resp.ok) {
          externalUrls[spec] = esmUrl;
          return;
        }
        const finalUrl = resp.url || esmUrl;
        let code = await resp.text();
        const wrapperMatch = code.match(/export\s+\*\s+from\s+["'](\/[^"']+)["']/);
        if (wrapperMatch && code.length < 400) {
          const innerResp = await fetch(new URL(wrapperMatch[1], finalUrl).href);
          if (innerResp.ok) code = await innerResp.text();
        }
        if (wasmMod?.link_angular_js) {
          const linkRes = JSON.parse(wasmMod.link_angular_js(`${spec}.mjs`, code));
          if (linkRes?.linked && typeof linkRes.code === 'string') {
            const esmOrigin = new URL(finalUrl).origin;
            const fixedCode = linkRes.code.replace(/(from\s+['"])(\/[^'"]+['"])/g, `$1${esmOrigin}$2`);
            linkedPkgCache.set(esmUrl, fixedCode);
            linkedInline[spec] = fixedCode;
            enqueueCodeDeps(fixedCode);
            return;
          }
        }
        linkedPkgCache.set(esmUrl, finalUrl);
        externalUrls[spec] = finalUrl;
      } catch {
        externalUrls[spec] = esmUrl;
      }
    };

    while (queue.length > 0) {
      const batch = queue.splice(0, 6);
      await Promise.all(batch.map((s) => resolveAndLinkSpec(s)));
    }
  } catch {}
  return { linkedInline, externalUrls };
}

export function assembleSandboxHtmlViaWasm(
  wasmMod: any,
  payload: {
    mode: 'live' | 'published';
    userHtml: string;
    cssText: string;
    theme: 'light' | 'dark';
    vendorModules: Record<string, string>;
    externalImports: Record<string, string>;
    hmrUpdates?: Record<string, string>;
    entrySrc?: string;
  },
): string {
  return wasmMod.assemble_sandbox_preview_html(JSON.stringify(payload));
}

export async function ensureServiceWorkerBridge() {
  if (typeof navigator === 'undefined' || !('serviceWorker' in navigator)) return;
  const swUrl = '/dockrs-sw.js?v=3';
  try {
    let reg = await navigator.serviceWorker.getRegistration('/');
    if (reg) {
      const activeUrl = reg.active?.scriptURL || '';
      if (reg.waiting) reg.waiting.postMessage({ type: 'SKIP_WAITING' });
      if (!activeUrl.endsWith(swUrl)) {
        await reg.unregister();
        reg = undefined;
      }
    }
    if (!reg) {
      reg = await navigator.serviceWorker.register(swUrl, { scope: '/' });
    } else {
      await reg.update().catch(() => {});
    }
    reg.active?.postMessage({ type: 'dockrs-sw-init' });
    if (!navigator.serviceWorker.controller) {
      await new Promise<void>((resolve) => {
        const timer = setTimeout(resolve, 450);
        navigator.serviceWorker.addEventListener(
          'controllerchange',
          () => {
            clearTimeout(timer);
            resolve();
          },
          { once: true },
        );
      });
    }
    if (!navigator.serviceWorker.controller && reg) {
      await reg.unregister().catch(() => {});
      const fresh = await navigator.serviceWorker.register(swUrl, { scope: '/' });
      fresh.active?.postMessage({ type: 'dockrs-sw-init' });
    }
  } catch {}
}

export function claimServiceWorkerBridge() {
  navigator.serviceWorker?.controller?.postMessage({ type: 'dockrs-sw-init' });
  void navigator.serviceWorker?.ready?.then((reg) => {
    reg.active?.postMessage({ type: 'dockrs-sw-init' });
  });
}

export function injectMaterialThemeHeadLinks(rawHtml: string): { html: string; changed: boolean } {
  let html = rawHtml;
  const iconTag =
    '<link rel="stylesheet" href="https://fonts.googleapis.com/icon?family=Material+Icons" />';
  const themeTag =
    '<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/@angular/material/prebuilt-themes/azure-blue.css" />';
  let changed = false;
  if (html && !html.includes('Material+Icons')) {
    html = html.includes('</head>') ? html.replace('</head>', `  ${iconTag}\n</head>`) : `${iconTag}\n${html}`;
    changed = true;
  }
  if (html && !html.includes('prebuilt-themes')) {
    html = html.includes('</head>') ? html.replace('</head>', `  ${themeTag}\n</head>`) : `${themeTag}\n${html}`;
    changed = true;
  }
  return { html, changed };
}

export function formatBundleStatsReport(
  emitted: Record<string, string>,
  cssText: string,
  durationMs: number,
): string {
  const lines = [
    'Initial chunk files          | Names           | Raw size',
    ...Object.entries(emitted).map(([p, c]) => {
      const name = p.split('/').pop()?.replace(/\.(js|mjs)$/, '') || 'chunk';
      const kb = `${(c.length / 1024).toFixed(2)} kB`;
      return `  ${p.replace(/^\//, '').padEnd(26)} | ${name.padEnd(15)} | ${kb}`;
    }),
    `  styles.css                 | styles          | ${(cssText.length / 1024).toFixed(2)} kB`,
    '',
    `✔ Application bundle generation complete. [${durationMs} ms]`,
  ];
  return lines.join('\n');
}
