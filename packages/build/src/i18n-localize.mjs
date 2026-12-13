import fs from 'node:fs';
import { copyFile, mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';

const require = createRequire(import.meta.url);
const {
  translateLocalizeCode: nativeTranslateLocalizeCode,
  translateLocalizeBundles: nativeTranslateLocalizeBundles,
} = require('@ngrs/compiler');

function decodeXmlEntities(str) {
  return String(str)
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&');
}

function normalizeXmlPlaceholders(xmlFragment) {
  // XLIFF 1.2 `<x id="INTERPOLATION" equiv-text="{{name}}"/>` & XLIFF 2.0 `<ph id="INTERPOLATION" equiv="{{name}}"/>`
  return xmlFragment
    .replace(/<x\b([^>]*)\/?>/gi, (_full, attrs) => {
      const idMatch = /\bid=["']([^"']+)["']/i.exec(attrs);
      if (idMatch) {
        return `{$${idMatch[1]}}`;
      }
      const eqMatch = /\bequiv-text=["']([^"']*)["']/i.exec(attrs);
      return eqMatch ? eqMatch[1] : '{$INTERPOLATION}';
    })
    .replace(/<ph\b([^>]*)\/?>/gi, (_full, attrs) => {
      const idMatch = /\bid=["']([^"']+)["']/i.exec(attrs);
      return idMatch ? `{$${idMatch[1]}}` : '{$INTERPOLATION}';
    });
}

/**
 * Parses Angular i18n translation files in JSON (`.json`), ARB (`.arb`), XLIFF 1.2 / 2.0
 * (`.xlf` / `.xliff`), or XTB (`.xtb`) format into a `Map<messageId, translatedString>`.
 *
 * @param {string} absPath
 * @param {{ duplicateIds?: string[] }} [options]
 */
export async function parseTranslationFile(absPath, options = {}) {
  const raw = await readFile(absPath, 'utf8');
  const ext = path.extname(absPath).toLowerCase();
  /** @type {Map<string, string>} */
  const translations = new Map();
  const recordEntry = (id, val) => {
    if (translations.has(id) && Array.isArray(options.duplicateIds)) {
      options.duplicateIds.push(id);
    }
    translations.set(id, val);
  };

  if (ext === '.json' || ext === '.arb') {
    const parsed = JSON.parse(raw);
    const map = parsed.translations || parsed;
    if (map && typeof map === 'object') {
      for (const [id, val] of Object.entries(map)) {
        // ARB metadata keys start with `@` (e.g. `@@locale`, `@greeting`)
        if (ext === '.arb' && id.startsWith('@')) continue;
        if (typeof val === 'string') {
          recordEntry(id, val);
        }
      }
    }
    return translations;
  }

  // XLIFF 1.2: <trans-unit id="..."> ... <target>...</target> ... </trans-unit>
  const xlf12Re = /<trans-unit\b[^>]*\bid="([^"]+)"[^>]*>([\s\S]*?)<\/trans-unit>/g;
  let m;
  while ((m = xlf12Re.exec(raw)) !== null) {
    const id = m[1];
    const body = m[2];
    const targetMatch = /<target\b[^>]*>([\s\S]*?)<\/target>/.exec(body);
    if (targetMatch) {
      recordEntry(id, decodeXmlEntities(normalizeXmlPlaceholders(targetMatch[1])));
    }
  }

  // XLIFF 2.0: <unit id="..."> ... <target>...</target> ... </unit>
  if (translations.size === 0) {
    const xlf20Re = /<unit\b[^>]*\bid="([^"]+)"[^>]*>([\s\S]*?)<\/unit>/g;
    while ((m = xlf20Re.exec(raw)) !== null) {
      const id = m[1];
      const body = m[2];
      const targetMatch = /<target\b[^>]*>([\s\S]*?)<\/target>/.exec(body);
      if (targetMatch) {
        recordEntry(id, decodeXmlEntities(normalizeXmlPlaceholders(targetMatch[1])));
      }
    }
  }

  // XTB: <translation id="...">...</translation>
  if (translations.size === 0) {
    const xtbRe = /<translation\b[^>]*\bid="([^"]+)"[^>]*>([\s\S]*?)<\/translation>/g;
    while ((m = xtbRe.exec(raw)) !== null) {
      recordEntry(m[1], decodeXmlEntities(normalizeXmlPlaceholders(m[2])));
    }
  }

  return translations;
}

/**
 * Translates `$localize`:@@id:Source text`` tagged template literals and `$localize([...], ...)`
 * helper calls in emitted JS code using the native Rust lexer (handling nested `{ ... }` inside
 * `${ ... }`, named placeholder reordering across languages, and downleveled APF calls).
 */
export function translateLocalizedCode(code, translations, { missingIds = [] } = {}) {
  if (!code || !code.includes('$localize')) {
    return code;
  }

  const transObj =
    translations instanceof Map ? Object.fromEntries(translations.entries()) : translations || {};

  if (typeof nativeTranslateLocalizeCode === 'function') {
    const res = nativeTranslateLocalizeCode(code, transObj);
    if (Array.isArray(res.missingIds) && res.missingIds.length > 0) {
      missingIds.push(...res.missingIds);
    }
    return res.code;
  }

  // Pure-JS fallback if invoked before native addon rebuild
  const localizeRe = /\$localize\s*`((?:\\[\s\S]|[^`])*)`/g;
  return code.replace(localizeRe, (_fullMatch, templateBody) => {
    const metaMatch = /^:((?:\\:|[^:])*):([\s\S]*)$/.exec(templateBody);
    if (!metaMatch) {
      return `\`${templateBody}\``;
    }
    const meta = metaMatch[1];
    const messageBody = metaMatch[2];
    const idMatch = /@@([^:|]+)$/.exec(meta);
    const msgId = idMatch ? idMatch[1] : messageBody;
    const exprs = [];
    const strippedSource = messageBody.replace(/\$\{([^}]+)\}(?::([^:]*):)?/g, (_m, expr) => {
      const idx = exprs.length;
      exprs.push(expr);
      return `{$PH_${idx}}`;
    });
    const translated = Object.prototype.hasOwnProperty.call(transObj, msgId)
      ? transObj[msgId]
      : undefined;
    if (translated === undefined) {
      missingIds.push(msgId);
      const fallback = strippedSource.replace(/\{\$PH_(\d+)\}/g, (_m, i) => `\${${exprs[Number(i)]}}`);
      return `\`${fallback}\``;
    }
    let exprIdx = 0;
    const interpolated = translated
      .replace(/\{\$[^}]+\}/g, () => `\${${exprs[exprIdx++] ?? ''}}`)
      .replace(/`/g, '\\`');
    return `\`${interpolated}\``;
  });
}

async function collectStagingFiles(rootDir, curDir = rootDir, out = []) {
  const entries = await readdir(curDir, { withFileTypes: true });
  for (const ent of entries) {
    const abs = path.join(curDir, ent.name);
    const rel = path.relative(rootDir, abs);
    if (ent.isDirectory()) {
      await collectStagingFiles(rootDir, abs, out);
    } else if (ent.isFile()) {
      out.push({ abs, rel, name: ent.name });
    }
  }
  return out;
}

function rewriteLocaleIndexHtml(rawHtml, locale, localeBaseHref) {
  let html = rawHtml;
  if (/<html\b[^>]*\blang=/.test(html)) {
    html = html.replace(/(<html\b[^>]*\blang=)["'][^"']*["']/, `$1"${locale}"`);
  } else {
    html = html.replace(/<html\b/, `<html lang="${locale}"`);
  }
  if (typeof localeBaseHref === 'string') {
    if (/<base\b[^>]*\bhref=/.test(html)) {
      html = html.replace(/(<base\b[^>]*\bhref=)["'][^"']*["']/, `$1"${localeBaseHref}"`);
    } else if (/<head\b[^>]*>/i.test(html)) {
      html = html.replace(/<head\b[^>]*>/i, (m) => `${m}\n  <base href="${localeBaseHref}">`);
    }
  }
  return html;
}

/**
 * Runs Angular multi-locale i18n post-processing on an already-emitted browser build directory,
 * generating per-locale output subdirectories (`browser/<locale>/`) in parallel via Native Rust + Rayon.
 */
export async function applyI18nLocalizeBuilds({
  browserOutDir,
  i18nConfig,
  localizeOption,
  workspaceRoot,
  missingTranslation = 'warning',
  duplicateTranslation = 'warning',
  logger = console,
}) {
  if (!localizeOption || !i18nConfig) {
    return { localizedLocales: [] };
  }

  const sourceLocale =
    typeof i18nConfig.sourceLocale === 'string'
      ? i18nConfig.sourceLocale
      : i18nConfig.sourceLocale?.code || 'en-US';
  const configuredLocales = i18nConfig.locales || {};

  const targetLocales =
    localizeOption === true
      ? [sourceLocale, ...Object.keys(configuredLocales)]
      : Array.isArray(localizeOption)
        ? localizeOption
        : [];

  const uniqueLocales = [...new Set(targetLocales)];
  if (uniqueLocales.length === 0) {
    return { localizedLocales: [] };
  }

  const stagingDir = path.join(browserOutDir, '__ngrs_i18n_base__');
  await mkdir(stagingDir, { recursive: true });
  const topEntries = await readdir(browserOutDir, { withFileTypes: true });
  for (const ent of topEntries) {
    if (ent.name === '__ngrs_i18n_base__') continue;
    fs.renameSync(path.join(browserOutDir, ent.name), path.join(stagingDir, ent.name));
  }

  const localizedLocales = [];
  const errors = [];

  try {
    // 1. Read staging files once so multi-locale builds never re-read the same JS chunks N times
    const allStagingFiles = await collectStagingFiles(stagingDir);
    const localizeJsFiles = [];
    const plainAssetFiles = [];
    const htmlTemplates = new Map();

    await Promise.all(
      allStagingFiles.map(async (item) => {
        if (item.name.endsWith('.js') || item.name.endsWith('.mjs')) {
          const content = await readFile(item.abs, 'utf8');
          if (content.includes('$localize')) {
            localizeJsFiles.push({ path: item.rel, content });
          } else {
            plainAssetFiles.push(item);
          }
        } else if (item.name === 'index.html') {
          htmlTemplates.set(item.rel, await readFile(item.abs, 'utf8'));
        } else {
          plainAssetFiles.push(item);
        }
      }),
    );

    const sourceLocaleObj =
      typeof i18nConfig.sourceLocale === 'object' && i18nConfig.sourceLocale !== null
        ? i18nConfig.sourceLocale
        : null;

    // 2. Parse each locale's translation dictionaries
    const localePlans = [];
    for (const locale of uniqueLocales) {
      const isSource = locale === sourceLocale;
      const localeCfg = isSource ? sourceLocaleObj : configuredLocales[locale];
      const translations = new Map();
      let subPathDir = locale;
      let explicitBaseHref;

      if (localeCfg && typeof localeCfg === 'object' && !Array.isArray(localeCfg)) {
        if (typeof localeCfg.subPath === 'string') {
          subPathDir = localeCfg.subPath.replace(/^\/+|\/+$/g, '');
        }
        if (typeof localeCfg.baseHref === 'string') {
          explicitBaseHref = localeCfg.baseHref;
        }
      }

      const effectiveBaseHref =
        explicitBaseHref !== undefined
          ? explicitBaseHref
          : subPathDir
            ? `/${subPathDir}/`
            : '/';

      if (!isSource && localeCfg) {
        const transFiles =
          typeof localeCfg === 'string'
            ? [localeCfg]
            : Array.isArray(localeCfg)
              ? localeCfg
              : Array.isArray(localeCfg.translation)
                ? localeCfg.translation
                : localeCfg.translation
                  ? [localeCfg.translation]
                  : [];
        const duplicateIds = [];
        for (const relFile of transFiles) {
          const absFile = path.resolve(workspaceRoot, relFile);
          if (fs.existsSync(absFile)) {
            const parsed = await parseTranslationFile(absFile, { duplicateIds });
            for (const [k, v] of parsed.entries()) {
              if (translations.has(k)) {
                duplicateIds.push(k);
              }
              translations.set(k, v);
            }
          }
        }
        if (duplicateIds.length > 0 && duplicateTranslation !== 'ignore') {
          const dupMsg = `Locale "${locale}" has duplicate translations for ${duplicateIds.length} message ID(s): ${[...new Set(duplicateIds)].slice(0, 5).join(', ')}`;
          if (duplicateTranslation === 'error') {
            errors.push(dupMsg);
          } else if (duplicateTranslation === 'warning') {
            logger.warn?.(dupMsg);
          }
        }
      }

      localePlans.push({
        locale,
        isSourceLocale: isSource,
        baseHrefSubPath: subPathDir,
        effectiveBaseHref,
        localeOutDir: subPathDir ? path.join(browserOutDir, subPathDir) : browserOutDir,
        translations,
      });
    }

    // 3. Translate all `$localize` JS bundles across all locales in one parallel Rust Rayon call!
    let batchOutputsByLocale = null;
    if (localizeJsFiles.length > 0 && typeof nativeTranslateLocalizeBundles === 'function') {
      const batchRes = nativeTranslateLocalizeBundles(
        localizeJsFiles,
        localePlans.map((p) => ({
          locale: p.locale,
          isSourceLocale: p.isSourceLocale,
          translations: Object.fromEntries(p.translations.entries()),
        })),
      );
      batchOutputsByLocale = new Map(batchRes.map((r) => [r.locale, r]));
    }

    // 4. Write localized bundles, rewritten `index.html`, and shared static assets concurrently
    for (const plan of localePlans) {
      const { locale, isSourceLocale, baseHrefSubPath, effectiveBaseHref, localeOutDir, translations } = plan;
      await mkdir(localeOutDir, { recursive: true });
      const missingIds = [];

      const writeTasks = [];
      if (batchOutputsByLocale?.has(locale)) {
        const rustLocaleOut = batchOutputsByLocale.get(locale);
        missingIds.push(...(rustLocaleOut.missingIds || []));
        for (const vf of rustLocaleOut.files) {
          const dest = path.join(localeOutDir, vf.path);
          writeTasks.push(
            mkdir(path.dirname(dest), { recursive: true }).then(() =>
              writeFile(dest, vf.content, 'utf8'),
            ),
          );
        }
      } else {
        for (const vf of localizeJsFiles) {
          const translated = translateLocalizedCode(vf.content, translations, { missingIds });
          const dest = path.join(localeOutDir, vf.path);
          writeTasks.push(
            mkdir(path.dirname(dest), { recursive: true }).then(() =>
              writeFile(dest, translated, 'utf8'),
            ),
          );
        }
      }

      for (const [relHtml, rawHtml] of htmlTemplates.entries()) {
        const dest = path.join(localeOutDir, relHtml);
        const localizedHtml = rewriteLocaleIndexHtml(rawHtml, locale, effectiveBaseHref);
        writeTasks.push(
          mkdir(path.dirname(dest), { recursive: true }).then(() =>
            writeFile(dest, localizedHtml, 'utf8'),
          ),
        );
      }

      for (const asset of plainAssetFiles) {
        const dest = path.join(localeOutDir, asset.rel);
        writeTasks.push(
          mkdir(path.dirname(dest), { recursive: true }).then(() => copyFile(asset.abs, dest)),
        );
      }

      await Promise.all(writeTasks);

      if (!isSourceLocale && missingIds.length > 0) {
        const msg = `Locale "${locale}" is missing translations for ${missingIds.length} message(s): ${missingIds.slice(0, 5).join(', ')}`;
        if (missingTranslation === 'error') {
          errors.push(msg);
        } else if (missingTranslation === 'warning') {
          logger.warn?.(msg);
        }
      }

      localizedLocales.push({ locale, outDir: localeOutDir, subPath: baseHrefSubPath });
    }
  } finally {
    fs.rmSync(stagingDir, { recursive: true, force: true });
  }

  return { localizedLocales, errors };
}
