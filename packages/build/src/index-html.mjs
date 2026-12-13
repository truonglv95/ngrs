import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';

const localRequire = createRequire(import.meta.url);
const {
  inlineCriticalCss: nativeInlineCriticalCss,
  diskCacheGet,
  diskCacheSet,
} = localRequire('@ngrs/compiler');

const WOFF2_USER_AGENT =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';

const EXTERNAL_FONT_HOSTS = new Set([
  'fonts.googleapis.com',
  'fonts.gstatic.com',
  'use.typekit.net',
]);

function escapeAttr(value) {
  return String(value).replace(/&/g, '&amp;').replace(/"/g, '&quot;');
}

function applyDeployUrl(href, deployUrl) {
  if (!deployUrl) {
    return href;
  }
  if (/^(?:(?:\w+:)?\/\/|data:|chrome:|\/)/.test(href)) {
    return href;
  }
  return `${deployUrl}${href}`;
}

function computeSri(content) {
  const digest = createHash('sha384').update(content, 'utf8').digest('base64');
  return `sha384-${digest}`;
}

function injectOrUpdateBaseHref(html, baseHref) {
  if (typeof baseHref !== 'string') {
    return html;
  }
  const escaped = escapeAttr(baseHref);
  const existingBaseRe = /<base\b[^>]*>/i;
  if (existingBaseRe.test(html)) {
    return html.replace(existingBaseRe, (tag) => {
      if (/\bhref\s*=/i.test(tag)) {
        return tag.replace(/\bhref\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/i, `href="${escaped}"`);
      }
      return tag.replace(/\/?>$/, ` href="${escaped}">`);
    });
  }

  const headOpenRe = /<head\b[^>]*>/i;
  if (headOpenRe.test(html)) {
    return html.replace(headOpenRe, (match) => `${match}\n  <base href="${escaped}">`);
  }

  return `<base href="${escaped}">\n${html}`;
}

function insertBeforeClosingTag(html, tagName, snippet) {
  if (!snippet) {
    return html;
  }
  const closeRe = new RegExp(`</${tagName}\\s*>`, 'i');
  if (closeRe.test(html)) {
    return html.replace(closeRe, (match) => `  ${snippet}\n${match}`);
  }
  return `${html}\n${snippet}`;
}

/**
 * Augments `index.html` with `<base href="...">`, `<link rel="modulepreload">` hints, global
 * stylesheet `<link>` tags, global `<script defer>` tags, polyfill `<script type="module">`, and
 * the main/entry `<script type="module">` tag (matching `@angular/build` `augmentIndexHtml` conventions).
 *
 * @param {object} params
 * @param {string} params.html
 * @param {string} [params.baseHref]
 * @param {string} [params.deployUrl]
 * @param {'none' | 'anonymous' | 'use-credentials'} [params.crossOrigin]
 * @param {boolean} [params.sri]
 * @param {string[]} [params.modulePreloads]
 * @param {Array<{ href: string, content?: string }>} [params.styles]
 * @param {Array<{ src: string, isModule?: boolean, defer?: boolean, content?: string }>} [params.scripts]
 * @returns {string}
 */
export function transformIndexHtmlContent({
  html,
  baseHref,
  deployUrl,
  crossOrigin = 'none',
  sri = false,
  modulePreloads = [],
  styles = [],
  scripts = [],
}) {
  let effectiveCrossOrigin = crossOrigin || 'none';
  if (sri && effectiveCrossOrigin === 'none') {
    effectiveCrossOrigin = 'anonymous';
  }

  let output = injectOrUpdateBaseHref(html, baseHref);

  const linkTags = [];
  for (const preloadHref of modulePreloads) {
    const resolvedPreload = applyDeployUrl(preloadHref, deployUrl);
    const attrs = [`rel="modulepreload"`, `href="${escapeAttr(resolvedPreload)}"`];
    if (effectiveCrossOrigin !== 'none') {
      attrs.push(`crossorigin="${escapeAttr(effectiveCrossOrigin)}"`);
    }
    linkTags.push(`<link ${attrs.join(' ')}>`);
  }
  for (const style of styles) {
    const resolvedHref = applyDeployUrl(style.href, deployUrl);
    const attrs = [`rel="stylesheet"`, `href="${escapeAttr(resolvedHref)}"`];
    if (effectiveCrossOrigin !== 'none') {
      attrs.push(`crossorigin="${escapeAttr(effectiveCrossOrigin)}"`);
    }
    if (sri && typeof style.content === 'string') {
      attrs.push(`integrity="${computeSri(style.content)}"`);
    }
    linkTags.push(`<link ${attrs.join(' ')}>`);
  }

  const scriptTags = [];
  for (const script of scripts) {
    const resolvedSrc = applyDeployUrl(script.src, deployUrl);
    const attrs = [`src="${escapeAttr(resolvedSrc)}"`];
    if (script.isModule) {
      attrs.push(`type="module"`);
    } else if (script.defer !== false) {
      attrs.push(`defer`);
    }
    if (effectiveCrossOrigin !== 'none') {
      attrs.push(`crossorigin="${escapeAttr(effectiveCrossOrigin)}"`);
    }
    if (sri && typeof script.content === 'string') {
      attrs.push(`integrity="${computeSri(script.content)}"`);
    }
    scriptTags.push(`<script ${attrs.join(' ')}></script>`);
  }

  if (linkTags.length > 0) {
    output = insertBeforeClosingTag(output, 'head', linkTags.join('\n  '));
  }
  if (scriptTags.length > 0) {
    output = insertBeforeClosingTag(output, 'body', scriptTags.join('\n  '));
  }

  return output;
}

/**
 * Inlines critical above-the-fold CSS (`:root`, matching DOM selectors, `@font-face`, `@keyframes`,
 * `@media`) into `index.html` and converts local stylesheet `<link>` tags into non-blocking
 * `media="print"` async links with `<noscript>` fallbacks and `ngCspNonce` / `ngCspMedia` CSP
 * support, powered 100% by the native Rust engine in `@ngrs/compiler` (zero JS dependencies).
 *
 * @param {string} html
 * @param {{ outputPath: string, deployUrl?: string, minify?: boolean, autoCsp?: boolean, stylesheets?: Record<string, string> }} options
 * @returns {Promise<{ content: string, warnings: string[], errors: string[] }>}
 */
export async function inlineCriticalCssInHtml(html, options) {
  if (typeof nativeInlineCriticalCss !== 'function') {
    return { content: html, warnings: [], errors: [] };
  }
  const content = nativeInlineCriticalCss(html, {
    outputPath: options.outputPath,
    deployUrl: options.deployUrl,
    minify: Boolean(options.minify),
    autoCsp: Boolean(options.autoCsp),
    stylesheets: options.stylesheets,
  });
  return {
    content,
    warnings: [],
    errors: [],
  };
}

function minifyFontCss(css) {
  return String(css)
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/\s*\n\s*/g, '')
    .replace(/\s*([{}:;,])\s*/g, '$1')
    .replace(/;}/g, '}')
    .trim();
}

/**
 * Inlines external Google Fonts (`fonts.googleapis.com`) and Adobe Fonts (`use.typekit.net`)
 * `<link rel="stylesheet" href="...">` tags into `<style>` blocks (1:1 with `@angular/build`
 * `optimization.fonts.inline`), caching responses in `.angular/cache/ngrs-fonts` and falling
 * back gracefully when offline.
 *
 * @param {string} html
 * @param {{ cacheDir?: string, minify?: boolean, fetchImpl?: typeof fetch }} [options]
 */
export async function inlineExternalFontsInHtml(html, options = {}) {
  if (!html || !/<link\b/i.test(html)) {
    return { content: html, warnings: [] };
  }

  const linkTagRe = /<link\b[^>]*>/gi;
  const matches = [...html.matchAll(linkTagRe)];
  if (matches.length === 0) {
    return { content: html, warnings: [] };
  }

  const fetchFn = options.fetchImpl || globalThis.fetch;
  const cacheDir = options.cacheDir || null;
  const minify = options.minify !== false;
  const warnings = [];
  let updatedHtml = html;

  for (const m of matches) {
    const tag = m[0];
    if (!/\brel\s*=\s*["']stylesheet["']/i.test(tag)) continue;
    const hrefMatch = /\bhref\s*=\s*["']([^"']+)["']/i.exec(tag);
    if (!hrefMatch) continue;

    const rawHref = hrefMatch[1].replace(/&amp;/g, '&');
    const normalizedUrlStr = rawHref.startsWith('//') ? `https:${rawHref}` : rawHref;
    let parsedUrl;
    try {
      parsedUrl = new URL(normalizedUrlStr);
    } catch {
      continue;
    }
    if (!EXTERNAL_FONT_HOSTS.has(parsedUrl.hostname)) {
      continue;
    }

    const cacheKey = createHash('sha256').update(parsedUrl.href).digest('hex');
    let fontCss = null;

    if (cacheDir && typeof diskCacheGet === 'function') {
      fontCss = diskCacheGet(cacheDir, 'fonts', cacheKey) ?? null;
    }

    if (fontCss === null && typeof fetchFn === 'function') {
      try {
        const res = await fetchFn(parsedUrl.href, {
          headers: { 'User-Agent': WOFF2_USER_AGENT },
          signal: AbortSignal.timeout ? AbortSignal.timeout(5000) : undefined,
        });
        if (res.ok) {
          fontCss = await res.text();
          if (cacheDir && fontCss && typeof diskCacheSet === 'function') {
            try {
              diskCacheSet(cacheDir, 'fonts', cacheKey, fontCss);
            } catch {}
          }
        } else {
          warnings.push(
            `Font inlining skipped for "${parsedUrl.href}" (HTTP ${res.status}).`,
          );
        }
      } catch (err) {
        warnings.push(
          `Font inlining skipped for "${parsedUrl.href}" (${err?.message || err}).`,
        );
      }
    }

    if (typeof fontCss === 'string' && fontCss.trim().length > 0) {
      const cssOut = minify ? minifyFontCss(fontCss) : fontCss;
      updatedHtml = updatedHtml.replace(tag, `<style>${cssOut}</style>`);
    }
  }

  return { content: updatedHtml, warnings };
}

const JS_SCRIPT_MIME_TYPES = new Set([
  'application/ecmascript',
  'application/javascript',
  'application/x-ecmascript',
  'application/x-javascript',
  'text/ecmascript',
  'text/javascript',
  'text/javascript1.0',
  'text/javascript1.1',
  'text/javascript1.2',
  'text/javascript1.3',
  'text/javascript1.4',
  'text/javascript1.5',
  'text/jscript',
  'text/livescript',
  'text/x-ecmascript',
  'text/x-javascript',
]);

function shouldDynamicallyLoadScriptType(typeVal) {
  if (!typeVal) return true;
  const trimmed = typeVal.trim().toLowerCase();
  if (trimmed === 'module') return true;
  const [essence] = trimmed.split(';', 1);
  return JS_SCRIPT_MIME_TYPES.has(essence.trim());
}

function hashCspScriptText(scriptText) {
  const hash = createHash('sha256')
    .update(scriptText.replace(/\r\n?/g, '\n'), 'utf8')
    .digest('base64');
  return `'sha256-${hash}'`;
}

function parseTagAttributes(attrText) {
  const attrs = new Map();
  const attrRe = /([^\s=/>"']+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>"']+)))?/g;
  for (const m of attrText.matchAll(attrRe)) {
    const key = m[1].toLowerCase();
    const val = m[2] ?? m[3] ?? m[4] ?? '';
    attrs.set(key, val);
  }
  return attrs;
}

function createAutoCspLoaderScript(srcList) {
  const formatted = srcList
    .map((s) => {
      const srcAttr = encodeURI(s.src).replaceAll("'", "\\'");
      const typeAttr = JSON.stringify(s.type ?? '').replaceAll('<', '\\u003c');
      const asyncAttr = Boolean(s.async);
      const deferAttr = Boolean(s.defer);
      const integrityAttr = JSON.stringify(s.integrity ?? null).replaceAll('<', '\\u003c');
      const crossOriginAttr = JSON.stringify(s.crossOrigin ?? null).replaceAll('<', '\\u003c');
      return `['${srcAttr}', ${typeAttr}, ${asyncAttr}, ${deferAttr}, ${integrityAttr}, ${crossOriginAttr}]`;
    })
    .join(',');

  return `(() => {
  const scripts = [${formatted}];
  scripts.forEach(function(scriptUrl) {
    const s = document.createElement('script');
    s.src = scriptUrl[0];
    s.type = scriptUrl[1];
    s.async = scriptUrl[2];
    s.defer = scriptUrl[3];
    if (scriptUrl[4]) {
      s.integrity = scriptUrl[4];
    }
    if (scriptUrl[5]) {
      s.crossOrigin = scriptUrl[5];
    }
    document.lastElementChild.appendChild(s);
  });
})();\n`;
}

/**
 * Generates hash-based strict-dynamic Content-Security-Policy (`security.autoCsp`), converting
 * external `<script src="...">` chains into hashed dynamic loader scripts and injecting a
 * `<meta http-equiv="Content-Security-Policy" ...>` tag into `<head>` (1:1 with `@angular/build`).
 *
 * @param {string} html
 * @param {boolean | { unsafeEval?: boolean }} autoCspOption
 * @returns {string}
 */
export function applyAutoCspToHtml(html, autoCspOption) {
  if (!html || !autoCspOption) return html;
  if (/<meta\s+http-equiv=["']Content-Security-Policy["']/i.test(html)) {
    return html;
  }

  const unsafeEval =
    typeof autoCspOption === 'object' && Boolean(autoCspOption?.unsafeEval);
  const hashes = [];

  // Process `<head>...</head>` and `<body>...</body>` scopes independently so consecutive
  // `<script src="...">` blocks flush before non-script tags or closing `</head>`/`</body>`.
  const tokenRe = /<script\b([^>]*)>([\s\S]*?)<\/script\s*>|<\/(?:head|body|html)\s*>|<[a-zA-Z][^>]*>/gi;
  let pendingSrcScripts = [];
  let result = '';
  let lastIdx = 0;

  const flushPending = () => {
    if (pendingSrcScripts.length === 0) return '';
    const loader = createAutoCspLoaderScript(pendingSrcScripts);
    pendingSrcScripts = [];
    hashes.push(hashCspScriptText(loader));
    return `<script>${loader}</script>`;
  };

  for (const match of html.matchAll(tokenRe)) {
    const idx = match.index ?? 0;
    const between = html.slice(lastIdx, idx);
    const fullToken = match[0];

    if (/^<script\b/i.test(fullToken)) {
      const attrs = parseTagAttributes(match[1] || '');
      const body = match[2] || '';
      const src = attrs.get('src');
      const type = attrs.get('type');

      if (src && shouldDynamicallyLoadScriptType(type)) {
        // Keep whitespace between consecutive external `<script src>` tags clean
        if (pendingSrcScripts.length === 0) {
          result += between;
        }
        const rawCrossOrigin = attrs.has('crossorigin') ? attrs.get('crossorigin') : undefined;
        pendingSrcScripts.push({
          src,
          type: type || undefined,
          async: attrs.has('async'),
          defer: attrs.has('defer'),
          integrity: attrs.get('integrity') || undefined,
          crossOrigin: rawCrossOrigin === '' ? 'anonymous' : rawCrossOrigin,
        });
      } else {
        result += flushPending();
        result += between;
        if (!src) {
          hashes.push(hashCspScriptText(body));
        }
        result += fullToken;
      }
    } else {
      result += flushPending();
      result += between;
      result += fullToken;
    }
    lastIdx = idx + fullToken.length;
  }

  result += flushPending();
  result += html.slice(lastIdx);

  const scriptSrcParts = [`'strict-dynamic'`, ...hashes, 'https:'];
  if (hashes.length > 0) {
    scriptSrcParts.push(`'unsafe-inline'`);
  }
  if (unsafeEval) {
    scriptSrcParts.push(`'unsafe-eval'`);
  }
  const cspContent =
    `script-src ${scriptSrcParts.join(' ')};` +
    `object-src 'none';` +
    `base-uri 'self';`;
  const metaTag = `<meta http-equiv="Content-Security-Policy" content="${escapeAttr(cspContent)}">`;

  if (/<head\b[^>]*>/i.test(result)) {
    return result.replace(/<head\b[^>]*>/i, (openHead) => `${openHead}\n  ${metaTag}`);
  }
  return `${metaTag}\n${result}`;
}
