import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { copyFile, readdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { parse as parseJsonc } from 'jsonc-parser';
import picomatch from 'picomatch';
import { toPosixPath } from './workspace.mjs';

async function walkDirFiles(rootDir) {
  const results = [];
  async function visit(dir, relPrefix) {
    let entries;
    try {
      entries = await readdir(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const ent of entries) {
      const full = path.join(dir, ent.name);
      const rel = relPrefix ? `${relPrefix}/${ent.name}` : ent.name;
      if (ent.isDirectory()) {
        await visit(full, rel);
      } else if (ent.isFile()) {
        results.push({ full, rel });
      }
    }
  }
  await visit(rootDir, '');
  return results;
}

function normalizeSwPattern(pattern) {
  const negated = pattern.startsWith('!');
  const raw = negated ? pattern.slice(1) : pattern;
  const clean = raw.startsWith('/') ? raw.slice(1) : raw;
  return { negated, matcher: picomatch(clean, { dot: true }) };
}

function matchResourcePatterns(relPosix, patterns = []) {
  if (!Array.isArray(patterns) || patterns.length === 0) return false;
  let matched = false;
  for (const raw of patterns) {
    if (typeof raw !== 'string') continue;
    const { negated, matcher } = normalizeSwPattern(raw);
    if (matcher(relPosix)) {
      matched = !negated;
    }
  }
  return matched;
}

function findAngularServiceWorkerDir(searchDirs) {
  for (const base of searchDirs) {
    if (!base) continue;
    let cur = path.resolve(base);
    while (true) {
      const cand = path.join(cur, 'node_modules', '@angular', 'service-worker');
      if (fs.existsSync(cand) && fs.statSync(cand).isDirectory()) {
        return cand;
      }
      const parent = path.dirname(cur);
      if (!parent || parent === cur) break;
      cur = parent;
    }
  }
  return null;
}

/**
 * Generates `ngsw.json` from `ngsw-config.json` and copies Angular service worker runtime scripts
 * (`ngsw-worker.js`, `safety-worker.js`, `worker-basic.min.js`) into `browserOutDir`.
 */
export async function augmentAppWithServiceWorker({
  workspaceRoot,
  projectRoot,
  browserOutDir,
  serviceWorkerConfigPath,
  baseHref = '/',
}) {
  const candidates =
    typeof serviceWorkerConfigPath === 'string' && serviceWorkerConfigPath.trim()
      ? [
          path.resolve(workspaceRoot, serviceWorkerConfigPath),
          path.resolve(projectRoot, serviceWorkerConfigPath),
        ]
      : [
          path.join(projectRoot, 'ngsw-config.json'),
          path.join(workspaceRoot, 'ngsw-config.json'),
        ];

  const configPath = candidates.find((p) => fs.existsSync(p));
  if (!configPath) {
    throw new Error(
      `Could not find Angular Service Worker configuration ("ngsw-config.json"). Checked: ${candidates.join(', ')}`,
    );
  }

  const rawCfg = parseJsonc(await readFile(configPath, 'utf8'), [], { allowTrailingComma: true }) || {};
  const normalizedBaseHref = baseHref.endsWith('/') ? baseHref : `${baseHref}/`;
  const allFiles = await walkDirFiles(browserOutDir);

  const hashTable = {};
  const claimedUrls = new Set();

  const assetGroups = [];
  for (const group of rawCfg.assetGroups || []) {
    const filePatterns = [
      ...(group.resources?.files || []),
      ...(group.resources?.versionedFiles || []),
    ];
    const matchedUrls = [];
    for (const { full, rel } of allFiles) {
      if (rel === 'ngsw.json' || rel === 'ngsw-worker.js' || rel === 'safety-worker.js') {
        continue;
      }
      if (matchResourcePatterns(rel, filePatterns)) {
        const url = `${normalizedBaseHref}${toPosixPath(rel)}`;
        if (!claimedUrls.has(url)) {
          claimedUrls.add(url);
          matchedUrls.push(url);
          const buf = await readFile(full);
          hashTable[url] = createHash('sha1').update(buf).digest('hex');
        }
      }
    }
    matchedUrls.sort();
    assetGroups.push({
      name: group.name,
      installMode: group.installMode || 'prefetch',
      updateMode: group.updateMode || group.installMode || 'prefetch',
      cacheQueryOptions: group.cacheQueryOptions || { ignoreVary: true },
      urls: matchedUrls,
      patterns: group.resources?.urls || [],
    });
  }

  const indexPath = rawCfg.index || '/index.html';
  const resolvedIndex = indexPath.startsWith('/')
    ? `${normalizedBaseHref}${indexPath.slice(1)}`
    : `${normalizedBaseHref}${indexPath}`;

  const manifest = {
    configVersion: 1,
    timestamp: Date.now(),
    ...(rawCfg.appData ? { appData: rawCfg.appData } : {}),
    index: resolvedIndex,
    assetGroups,
    dataGroups: Array.isArray(rawCfg.dataGroups) ? rawCfg.dataGroups : [],
    hashTable,
    navigationUrls: Array.isArray(rawCfg.navigationUrls)
      ? rawCfg.navigationUrls
      : [
          { positive: true, regex: '^\\/.*$' },
          { positive: false, regex: '^\\/(?:.+\\/)?[^/]*\\.[^/]*$' },
          { positive: false, regex: '^\\/(?:.+\\/)?[^/]*__[^/]*$' },
          { positive: false, regex: '^\\/(?:.+\\/)?[^/]*__[^/]*\\/.*$' },
        ],
    navigationRequestStrategy: rawCfg.navigationRequestStrategy || 'performance',
  };

  const ngswJsonPath = path.join(browserOutDir, 'ngsw.json');
  await writeFile(ngswJsonPath, JSON.stringify(manifest, null, 2) + '\n', 'utf8');

  // Copy official Angular service worker runtime files if `@angular/service-worker` is installed
  const swPkgDir = findAngularServiceWorkerDir([projectRoot, workspaceRoot]);
  const copiedWorkers = [];
  if (swPkgDir) {
    for (const workerFile of ['ngsw-worker.js', 'safety-worker.js', 'worker-basic.min.js']) {
      const src = path.join(swPkgDir, workerFile);
      if (fs.existsSync(src)) {
        await copyFile(src, path.join(browserOutDir, workerFile));
        copiedWorkers.push(workerFile);
      }
    }
  }

  return { ngswJsonPath, manifest, copiedWorkers };
}
