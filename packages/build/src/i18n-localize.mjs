import fs from 'node:fs';
import { copyFile, mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';

function decodeXmlEntities(str) {
  return String(str)
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&');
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
      const cleaned = targetMatch[1].replace(/<x\b[^>]*equiv-text="([^"]*)"[^>]*\/>/g, (_, eq) => eq);
      recordEntry(id, decodeXmlEntities(cleaned));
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
        recordEntry(id, decodeXmlEntities(targetMatch[1]));
      }
    }
  }

  // XTB: <translation id="...">...</translation>
  if (translations.size === 0) {
    const xtbRe = /<translation\b[^>]*\bid="([^"]+)"[^>]*>([\s\S]*?)<\/translation>/g;
    while ((m = xtbRe.exec(raw)) !== null) {
      recordEntry(m[1], decodeXmlEntities(m[2]));
    }
  }

  return translations;
}

/**
 * Translates `$localize`:@@id:Source text`` tagged template literals in emitted browser JS code.
 * Supports both simple string messages and interpolated placeholders (`${expr}:PH:`).
 */
export function translateLocalizedCode(code, translations, { missingIds = [] } = {}) {
  if (!code || !code.includes('$localize')) {
    return code;
  }

  // Matches `$localize` followed by a template literal `` `...` ``
  const localizeRe = /\$localize\s*`((?:\\[\s\S]|[^`])*)`/g;
  return code.replace(localizeRe, (fullMatch, templateBody) => {
    // Parse optional metadata block `:meaning|description@@customId:`
    const metaMatch = /^:((?:\\:|[^:])*):([\s\S]*)$/.exec(templateBody);
    if (!metaMatch) {
      return `\`${templateBody}\``;
    }
    const meta = metaMatch[1];
    const messageBody = metaMatch[2];
    const idMatch = /@@([^:|]+)$/.exec(meta);
    const msgId = idMatch ? idMatch[1] : messageBody;

    // Extract interpolation expressions `${expr}` in order
    const exprs = [];
    const strippedSource = messageBody.replace(/\$\{([^}]+)\}(?::([^:]*):)?/g, (_m, expr) => {
      const idx = exprs.length;
      exprs.push(expr);
      return `{$PH_${idx}}`;
    });

    const translated = translations.get(msgId);
    if (translated === undefined) {
      missingIds.push(msgId);
      // Strip Angular `:PH:` suffixes from source fallback
      const fallback = strippedSource.replace(/\{\$PH_(\d+)\}/g, (_m, i) => `\${${exprs[Number(i)]}}`);
      return `\`${fallback}\``;
    }

    // Substitute `{$INTERPOLATION}` / `{$PH_0}` / `{{0}}` placeholders back to `${expr}`
    let exprIdx = 0;
    const interpolated = translated
      .replace(/\{\$[^}]+\}/g, () => {
        const expr = exprs[exprIdx++] ?? '';
        return `\${${expr}}`;
      })
      .replace(/`/g, '\\`');

    return `\`${interpolated}\``;
  });
}

async function copyDirRecursive(srcDir, destDir, transformFile) {
  await mkdir(destDir, { recursive: true });
  const entries = await readdir(srcDir, { withFileTypes: true });
  for (const ent of entries) {
    const srcPath = path.join(srcDir, ent.name);
    const destPath = path.join(destDir, ent.name);
    if (ent.isDirectory()) {
      await copyDirRecursive(srcPath, destPath, transformFile);
    } else if (ent.isFile()) {
      const transformed = transformFile ? await transformFile(srcPath, ent.name) : null;
      if (transformed !== null) {
        await writeFile(destPath, transformed, 'utf8');
      } else {
        await copyFile(srcPath, destPath);
      }
    }
  }
}

/**
 * Runs Angular multi-locale i18n post-processing on an already-emitted browser build directory,
 * generating per-locale output subdirectories (`browser/<locale>/`) with translated JS bundles
 * and updated `<html lang="...">` + `<base href="/<locale>/">`.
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

  // Snapshot base build files into a temporary staging folder inside browserOutDir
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
    for (const locale of uniqueLocales) {
      const localeCfg = configuredLocales[locale];
      let translations = new Map();
      let baseHrefSubPath = locale;

      if (locale !== sourceLocale && localeCfg) {
        const transFiles =
          typeof localeCfg === 'string'
            ? [localeCfg]
            : Array.isArray(localeCfg.translation)
              ? localeCfg.translation
              : localeCfg.translation
                ? [localeCfg.translation]
                : [];
        if (typeof localeCfg === 'object' && typeof localeCfg.subPath === 'string') {
          baseHrefSubPath = localeCfg.subPath;
        } else if (typeof localeCfg === 'object' && typeof localeCfg.baseHref === 'string') {
          baseHrefSubPath = localeCfg.baseHref.replace(/^\/+|\/+$/g, '') || locale;
        }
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

      const localeOutDir = path.join(browserOutDir, baseHrefSubPath);
      const missingIds = [];

      await copyDirRecursive(stagingDir, localeOutDir, async (srcPath, fileName) => {
        if (fileName.endsWith('.js') || fileName.endsWith('.mjs')) {
          const code = await readFile(srcPath, 'utf8');
          if (!code.includes('$localize')) return null;
          return translateLocalizedCode(code, translations, { missingIds });
        }
        if (fileName === 'index.html') {
          let html = await readFile(srcPath, 'utf8');
          if (/<html\b[^>]*\blang=/.test(html)) {
            html = html.replace(/(<html\b[^>]*\blang=)["'][^"']*["']/, `$1"${locale}"`);
          } else {
            html = html.replace(/<html\b/, `<html lang="${locale}"`);
          }
          const localeBaseHref = `/${baseHrefSubPath}/`;
          if (/<base\b[^>]*\bhref=/.test(html)) {
            html = html.replace(/(<base\b[^>]*\bhref=)["'][^"']*["']/, `$1"${localeBaseHref}"`);
          }
          return html;
        }
        return null;
      });

      if (locale !== sourceLocale && missingIds.length > 0) {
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
