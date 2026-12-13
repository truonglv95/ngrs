import fs from 'node:fs';
import { mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { formatDiagnostics } from '@ngrs/vite';
import { createBuilder, createConsoleLogger } from '../../architect-compat.mjs';
import {
  loadWorkspace,
  parseTargetString,
  resolveProjectName,
  resolveTargetOptions,
} from '../../workspace.mjs';

const require = createRequire(import.meta.url);
const napi = require('@ngrs/compiler');

function decodeXmlEntities(str) {
  return String(str)
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&');
}

function escapeXml(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function xmlSourceToLocalizeText(xmlFragment) {
  return decodeXmlEntities(
    String(xmlFragment).replace(/<x\b([^>]*)\/?>/gi, (_m, attrs) => {
      const idMatch = /\bid=["']([^"']+)["']/i.exec(attrs);
      return idMatch ? `{$${idMatch[1]}}` : '{$INTERPOLATION}';
    }),
  );
}

async function scanTsLocalizeMessages(rootDir) {
  const messages = new Map();
  const ignoreDirs = new Set(['node_modules', 'dist', '.angular', '.git', 'out-tsc', 'coverage']);

  async function walk(dir) {
    let entries;
    try {
      entries = await readdir(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const ent of entries) {
      const full = path.join(dir, ent.name);
      if (ent.isDirectory()) {
        if (!ignoreDirs.has(ent.name)) await walk(full);
      } else if (ent.isFile() && /\.[cm]?tsx?$/.test(ent.name) && !/\.d\.[cm]?ts$/.test(ent.name)) {
        const text = await readFile(full, 'utf8').catch(() => '');
        if (!text.includes('$localize')) continue;
        const re = /\$localize\s*`((?:\\[\s\S]|[^`])*)`/g;
        for (const m of text.matchAll(re)) {
          const body = m[1];
          const metaMatch = /^:((?:\\:|[^:])*):([\s\S]*)$/.exec(body);
          const meta = metaMatch ? metaMatch[1] : '';
          const msgBody = metaMatch ? metaMatch[2] : body;
          const idMatch = /@@([^:|]+)$/.exec(meta);
          const id = idMatch ? idMatch[1].trim() : null;
          if (!id) continue;
          let idx = 0;
          const normalized = msgBody.replace(/\$\{[^}]+\}(?::([^:]+):)?/g, (_ph, customName) => {
            idx++;
            const phName = customName ? customName.trim() : idx === 1 ? 'PH' : `PH_${idx - 1}`;
            return `{$${phName}}`;
          });
          if (!messages.has(id)) {
            messages.set(id, normalized);
          }
        }
      }
    }
  }

  await walk(rootDir);
  return messages;
}

/**
 * Architect-compatible `executeExtractI18nBuilder` (`@ngrs/build:extract-i18n`).
 * Supports `xlf` (`xlif`/`xliff`), `xlf2` (`xliff2`), `xmb`, `json` (`legacy-migrate`), and `arb`,
 * extracting both Angular HTML template `i18n` attributes and TypeScript `$localize` tagged strings.
 */
export async function executeExtractI18nBuilder(options, context) {
  const workspaceRoot = context?.workspaceRoot || process.cwd();
  const logger = context?.logger || createConsoleLogger(false);

  const loaded = await loadWorkspace(workspaceRoot);
  const projectName = resolveProjectName(loaded.workspace, context?.target?.project);
  const projectObj = loaded.workspace.projects?.[projectName] || {};
  const sourceLocale =
    typeof projectObj?.i18n?.sourceLocale === 'string'
      ? projectObj.i18n.sourceLocale
      : projectObj?.i18n?.sourceLocale?.code || 'en-US';
  const targetSpecStr =
    options?.buildTarget || options?.browserTarget || `${projectName}:build`;
  const targetSpec = parseTargetString(targetSpecStr, projectName, 'build');
  const buildOpts = resolveTargetOptions(loaded.workspace, targetSpec);

  if (!buildOpts.tsConfig) {
    logger.error(`Missing "tsConfig" on target "${targetSpec.project}:${targetSpec.target}".`);
    return { success: false, outputFiles: [] };
  }

  const tsconfigPath = path.resolve(loaded.workspaceRoot, buildOpts.tsConfig);
  const outputPath = options?.outputPath
    ? path.resolve(loaded.workspaceRoot, options.outputPath)
    : loaded.workspaceRoot;

  const rawFormat = String(options?.format || 'xlf').toLowerCase();
  const isJsonLike = rawFormat === 'json' || rawFormat === 'arb' || rawFormat === 'legacy-migrate';
  const nativeFormat = isJsonLike
    ? 'xlf'
    : rawFormat === 'xlif' || rawFormat === 'xliff'
      ? 'xlf'
      : rawFormat === 'xliff2'
        ? 'xlf2'
        : rawFormat;

  const scratchDir = isJsonLike
    ? await fs.promises.mkdtemp(path.join(os.tmpdir(), 'ngrs-xi18n-'))
    : null;

  try {
    const defaultOutFile =
      options?.outFile ||
      (rawFormat === 'json' || rawFormat === 'legacy-migrate'
        ? 'messages.json'
        : rawFormat === 'arb'
          ? 'messages.arb'
          : rawFormat === 'xmb'
            ? 'messages.xmb'
            : 'messages.xlf');

    const result = napi.extractI18nForProject(tsconfigPath, {
      format: nativeFormat,
      outputPath: scratchDir || outputPath,
      outFile: isJsonLike ? 'messages.xlf' : defaultOutFile,
    });

    const { warnings, errors } = formatDiagnostics(result.diagnostics, loaded.workspaceRoot);
    for (const w of warnings) logger.warn(w);
    for (const e of errors) logger.error(e);

    if (result.exitCode !== 0) {
      return { success: false, outputFiles: [] };
    }

    const projectSourceDir = path.resolve(
      loaded.workspaceRoot,
      projectObj.sourceRoot || projectObj.root || 'src',
    );
    const tsMessages = await scanTsLocalizeMessages(projectSourceDir);

    if (isJsonLike) {
      const xlfPath = result.outputFiles?.[0] || path.join(scratchDir, 'messages.xlf');
      const xlfRaw = fs.existsSync(xlfPath) ? await readFile(xlfPath, 'utf8') : '';
      const translations = {};
      const unitRe = /<trans-unit\b[^>]*\bid="([^"]+)"[^>]*>([\s\S]*?)<\/trans-unit>/g;
      for (const m of xlfRaw.matchAll(unitRe)) {
        const id = m[1];
        const srcMatch = /<source>([\s\S]*?)<\/source>/.exec(m[2]);
        if (srcMatch) {
          translations[id] = xmlSourceToLocalizeText(srcMatch[1]);
        }
      }
      for (const [id, msgText] of tsMessages.entries()) {
        if (!(id in translations)) {
          translations[id] = msgText;
        }
      }

      const payload =
        rawFormat === 'arb'
          ? { '@@locale': sourceLocale, ...translations }
          : { locale: sourceLocale, translations };
      const finalFile = path.resolve(outputPath, defaultOutFile);
      await mkdir(path.dirname(finalFile), { recursive: true });
      await writeFile(finalFile, JSON.stringify(payload, null, 2) + '\n', 'utf8');
      logger.info(`Extracted i18n messages to: ${finalFile}`);
      return { success: true, outputFiles: [finalFile] };
    }

    // Augment XLIFF 1.2 / 2.0 output with any TypeScript `$localize` messages not in templates
    const emittedPath = result.outputFiles?.[0];
    if (emittedPath && fs.existsSync(emittedPath) && tsMessages.size > 0) {
      let xml = await readFile(emittedPath, 'utf8');
      if (nativeFormat === 'xlf' && xml.includes('</body>')) {
        const additions = [];
        for (const [id, msgText] of tsMessages.entries()) {
          if (!xml.includes(`id="${id}"`)) {
            additions.push(
              `      <trans-unit id="${escapeXml(id)}" datatype="html">\n        <source>${escapeXml(msgText)}</source>\n      </trans-unit>`,
            );
          }
        }
        if (additions.length > 0) {
          xml = xml.replace('</body>', `${additions.join('\n')}\n    </body>`);
          await writeFile(emittedPath, xml, 'utf8');
        }
      } else if (nativeFormat === 'xlf2' && xml.includes('</file>')) {
        const additions = [];
        for (const [id, msgText] of tsMessages.entries()) {
          if (!xml.includes(`id="${id}"`)) {
            additions.push(
              `    <unit id="${escapeXml(id)}">\n      <segment>\n        <source>${escapeXml(msgText)}</source>\n      </segment>\n    </unit>`,
            );
          }
        }
        if (additions.length > 0) {
          xml = xml.replace('</file>', `${additions.join('\n')}\n  </file>`);
          await writeFile(emittedPath, xml, 'utf8');
        }
      }
    }

    if (result.outputFiles.length > 0) {
      logger.info(`Extracted i18n messages to: ${result.outputFiles.join(', ')}`);
    }
    return {
      success: true,
      outputFiles: result.outputFiles,
    };
  } finally {
    if (scratchDir) {
      await rm(scratchDir, { recursive: true, force: true }).catch(() => {});
    }
  }
}

export const extractI18nBuilder = createBuilder(executeExtractI18nBuilder);
export default extractI18nBuilder;
