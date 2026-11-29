import path from 'node:path';
import { WriteStream } from 'node:tty';
import { stripVTControlCharacters } from 'node:util';
import { brotliCompress, constants as zlibConstants } from 'node:zlib';
import { formatSize } from './budgets.mjs';

const FAST_BROTLI_OPTIONS = {
  params: {
    [zlibConstants.BROTLI_PARAM_QUALITY]: 4,
  },
};

const SPINNER_FRAMES = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];

export const ansiColors = {
  bold: (s) => `\x1b[1m${s}\x1b[22m`,
  dim: (s) => `\x1b[2m${s}\x1b[22m`,
  green: (s) => `\x1b[32m${s}\x1b[39m`,
  yellow: (s) => `\x1b[33m${s}\x1b[39m`,
  cyan: (s) => `\x1b[36m${s}\x1b[39m`,
  magenta: (s) => `\x1b[35m${s}\x1b[39m`,
  redBright: (s) => `\x1b[91m${s}\x1b[39m`,
  yellowBright: (s) => `\x1b[93m${s}\x1b[39m`,
};

/**
 * 1:1 with `@angular/build/src/utils/color.ts` `supportColor`.
 */
export function supportColor(stream = process.stdout) {
  if (process.env.FORCE_COLOR !== undefined) {
    return process.env.FORCE_COLOR !== '0' && process.env.FORCE_COLOR !== 'false';
  }
  if (process.env.NO_COLOR !== undefined) {
    return false;
  }
  if (stream instanceof WriteStream) {
    return stream.hasColors();
  }
  try {
    return WriteStream.prototype.hasColors();
  } catch {
    return false;
  }
}

export function resolveColorsOption(explicitColors, stream = process.stdout) {
  if (typeof explicitColors === 'boolean') {
    return explicitColors;
  }
  return supportColor(stream);
}

export function isInteractiveLogger(logger) {
  // Silent mock loggers in programmatic tests typically omit `createChild`.
  return Boolean(logger && typeof logger.createChild === 'function');
}

/**
 * 1:1 with `@angular/build/src/tools/esbuild/utils.ts` `withSpinner` / `withNoProgress`.
 * Uses an unref'd Braille TTY spinner (`clearOutput: true`) on interactive terminals and
 * listr2's `❯` / `✔` SimpleRenderer format on non-TTY streams when `progress` is enabled.
 */
export async function withProgress(text, enabled, colors, logger, action) {
  if (!enabled || !isInteractiveLogger(logger)) {
    return action();
  }

  const outStream = logger?._progressStream || process.stdout;
  const y = (s) => (colors ? ansiColors.yellow(s) : s);
  const g = (s) => (colors ? ansiColors.green(s) : s);
  const r = (s) => (colors ? ansiColors.redBright(s) : s);

  if (outStream.isTTY) {
    let frameIdx = 0;
    const renderFrame = () => {
      const frame = SPINNER_FRAMES[frameIdx % SPINNER_FRAMES.length];
      frameIdx += 1;
      outStream.write(`\r\x1b[2K${y(frame)} ${text}`);
    };
    renderFrame();
    const timer = setInterval(renderFrame, 80);
    timer.unref?.();
    try {
      return await action();
    } finally {
      clearInterval(timer);
      outStream.write('\r\x1b[2K');
    }
  }

  outStream.write(`${y('❯')} ${text}\n`);
  try {
    const res = await action();
    outStream.write(`${g('✔')} ${text}\n`);
    return res;
  } catch (err) {
    outStream.write(`${r('✖')} ${text}\n`);
    throw err;
  }
}

/**
 * 1:1 with `@angular/build/src/tools/esbuild/utils.ts` `getEntryPointName`.
 */
export function getEntryPointName(entryPoint) {
  return path
    .basename(entryPoint)
    .replace(/(.*:)/, '')
    .replace(/\.[cm]?[jt]sx?$/, '')
    .replace(/[\\/.]/g, '-');
}

/**
 * 1:1 with `@angular/build/src/tools/esbuild/utils.ts` `calculateEstimatedTransferSizes`.
 * Uses async `node:zlib.brotliCompress` for JS/CSS files >= 1024 bytes.
 *
 * @param {Array<{ path: string, contents: Buffer | Uint8Array | string }>} outputFiles
 * @returns {Promise<Map<string, number>>}
 */
export async function calculateEstimatedTransferSizes(outputFiles) {
  const sizes = new Map();
  if (!outputFiles || outputFiles.length === 0) {
    return sizes;
  }

  return new Promise((resolve, reject) => {
    let completeCount = 0;
    for (const outputFile of outputFiles) {
      if (!/\.(?:css|m?js)$/.test(outputFile.path)) {
        completeCount += 1;
        continue;
      }

      const buf =
        typeof outputFile.contents === 'string'
          ? Buffer.from(outputFile.contents, 'utf8')
          : outputFile.contents;

      if (buf.byteLength < 1024) {
        sizes.set(outputFile.path, buf.byteLength);
        completeCount += 1;
        continue;
      }

      brotliCompress(buf, FAST_BROTLI_OPTIONS, (error, result) => {
        if (error) {
          reject(error);
          return;
        }
        sizes.set(outputFile.path, result.byteLength);
        completeCount += 1;
        if (completeCount >= outputFiles.length) {
          resolve(sizes);
        }
      });
    }

    if (completeCount >= outputFiles.length) {
      resolve(sizes);
    }
  });
}

function generateBuildStatsData(
  data,
  colors,
  showTotalSize,
  showEstimatedTransferSize,
  budgetFailures,
  verbose,
) {
  if (data.length === 0) {
    return [];
  }

  const g = (x) => (colors ? ansiColors.green(x) : x);
  const c = (x) => (colors ? ansiColors.cyan(x) : x);
  const r = (x) => (colors ? ansiColors.redBright(x) : x);
  const y = (x) => (colors ? ansiColors.yellowBright(x) : x);
  const bold = (x) => (colors ? ansiColors.bold(x) : x);
  const dim = (x) => (colors ? ansiColors.dim(x) : x);

  const budgets = new Map();
  if (budgetFailures) {
    for (const { label, severity } of budgetFailures) {
      if (label && (!budgets.has(label) || budgets.get(label) === 'warning')) {
        budgets.set(label, severity);
      }
    }
  }

  const getSizeColor = (name, file, defaultColor = c) => {
    const severity = budgets.get(name) || (file && budgets.get(file));
    switch (severity) {
      case 'warning':
        return y;
      case 'error':
        return r;
      default:
        return defaultColor;
    }
  };

  const changedEntryChunksStats = [];
  const changedLazyChunksStats = [];

  let initialTotalRawSize = 0;
  let changedLazyChunksCount = 0;
  let initialTotalEstimatedTransferSize;
  const maxLazyChunksWithoutBudgetFailures = 15;

  const sorted = [...data].sort((a, b) => {
    if (a.stats[2] > b.stats[2]) return -1;
    if (a.stats[2] < b.stats[2]) return 1;
    return 0;
  });

  for (const { initial, stats } of sorted) {
    const [files, names, rawSize, estimatedTransferSize] = stats;
    if (
      !initial &&
      !verbose &&
      changedLazyChunksStats.length >= maxLazyChunksWithoutBudgetFailures &&
      !budgets.has(names) &&
      !budgets.has(files)
    ) {
      changedLazyChunksCount += 1;
      continue;
    }

    const getRawSizeColor = getSizeColor(names, files);
    let row;
    if (showEstimatedTransferSize) {
      row = [
        g(files),
        dim(names),
        getRawSizeColor(typeof rawSize === 'number' ? formatSize(rawSize) : rawSize),
        c(
          typeof estimatedTransferSize === 'number'
            ? formatSize(estimatedTransferSize)
            : estimatedTransferSize,
        ),
      ];
    } else {
      row = [
        g(files),
        dim(names),
        getRawSizeColor(typeof rawSize === 'number' ? formatSize(rawSize) : rawSize),
        '',
      ];
    }

    if (initial) {
      changedEntryChunksStats.push(row);
      if (typeof rawSize === 'number') {
        initialTotalRawSize += rawSize;
      }
      if (showEstimatedTransferSize && typeof estimatedTransferSize === 'number') {
        if (initialTotalEstimatedTransferSize === undefined) {
          initialTotalEstimatedTransferSize = 0;
        }
        initialTotalEstimatedTransferSize += estimatedTransferSize;
      }
    } else {
      changedLazyChunksStats.push(row);
      changedLazyChunksCount += 1;
    }
  }

  const bundleInfo = [];
  const baseTitles = ['Names', 'Raw size'];
  if (showEstimatedTransferSize) {
    baseTitles.push('Estimated transfer size');
  }

  if (changedEntryChunksStats.length) {
    bundleInfo.push(['Initial chunk files', ...baseTitles].map(bold), ...changedEntryChunksStats);

    if (showTotalSize) {
      const initialSizeTotalColor = getSizeColor('bundle initial', undefined, (x) => x);
      const totalSizeElements = [
        ' ',
        'Initial total',
        initialSizeTotalColor(formatSize(initialTotalRawSize)),
      ];
      if (showEstimatedTransferSize) {
        totalSizeElements.push(
          typeof initialTotalEstimatedTransferSize === 'number'
            ? formatSize(initialTotalEstimatedTransferSize)
            : '-',
        );
      }
      bundleInfo.push([], totalSizeElements.map(bold));
    }
  }

  if (changedEntryChunksStats.length && changedLazyChunksStats.length) {
    bundleInfo.push([]);
  }

  if (changedLazyChunksStats.length) {
    bundleInfo.push(['Lazy chunk files', ...baseTitles].map(bold), ...changedLazyChunksStats);

    if (changedLazyChunksCount > changedLazyChunksStats.length) {
      bundleInfo.push([
        dim(
          `...and ${changedLazyChunksCount - changedLazyChunksStats.length} more lazy chunks files. ` +
            'Use "--verbose" to show all the files.',
        ),
      ]);
    }
  }

  return bundleInfo;
}

function generateTableText(bundleInfo, colors) {
  const skipText = (value) => value.includes('...and ');
  const longest = [];
  for (const item of bundleInfo) {
    for (let i = 0; i < item.length; i++) {
      if (item[i] === undefined) {
        continue;
      }
      const currentItem = item[i].toString();
      if (skipText(currentItem)) {
        continue;
      }
      const currentLongest = (longest[i] ??= 0);
      const currentItemLength = stripVTControlCharacters(currentItem).length;
      if (currentLongest < currentItemLength) {
        longest[i] = currentItemLength;
      }
    }
  }

  const separator = colors ? ansiColors.dim(' | ') : ' | ';
  const outputTable = [];
  for (const rawItem of bundleInfo) {
    const item = [...rawItem];
    for (let i = 0; i < longest.length; i++) {
      if (item[i] === undefined) {
        continue;
      }
      const currentItem = item[i].toString();
      if (skipText(currentItem)) {
        continue;
      }
      const currentItemLength = stripVTControlCharacters(currentItem).length;
      const stringPad = ' '.repeat(longest[i] - currentItemLength);
      item[i] = i >= 2 ? stringPad + currentItem : currentItem + stringPad;
    }
    outputTable.push(item.join(separator));
  }

  return outputTable.join('\n');
}

/**
 * 1:1 with `@angular/build/src/utils/stats-table.ts` `generateEsbuildBuildStatsTable`.
 */
export function generateEsbuildBuildStatsTable(
  [browserStats, serverStats],
  colors,
  showTotalSize,
  showEstimatedTransferSize,
  budgetFailures,
  verbose,
) {
  const bundleInfo = generateBuildStatsData(
    browserStats,
    colors,
    showTotalSize,
    showEstimatedTransferSize,
    budgetFailures,
    verbose,
  );

  if (serverStats?.length) {
    const m = (x) => (colors ? ansiColors.magenta(x) : x);
    if (browserStats.length) {
      bundleInfo.unshift([m('Browser bundles')]);
      bundleInfo.push([], []);
    }
    bundleInfo.push(
      [m('Server bundles')],
      ...generateBuildStatsData(serverStats, colors, false, false, undefined, verbose),
    );
  }

  return generateTableText(bundleInfo, colors);
}

/**
 * Formats warning or error messages in Angular CLI / esbuild format (`▲ [WARNING]` / `✘ [ERROR]`).
 */
export function formatBuildMessage(text, kind, colors) {
  const raw = String(text);
  const plain = stripVTControlCharacters(raw).trimStart();
  if (plain.startsWith('▲ [WARNING]') || plain.startsWith('✘ [ERROR]')) {
    return raw.endsWith('\n') ? raw : `${raw}\n`;
  }
  const clean = raw.trim();
  const isError = kind === 'error';
  const badge = isError ? '✘ [ERROR]' : '▲ [WARNING]';
  const colorBadge = colors
    ? isError
      ? ansiColors.redBright(ansiColors.bold(badge))
      : ansiColors.yellowBright(ansiColors.bold(badge))
    : badge;
  const lines = clean.split('\n');
  const headline = colors ? ansiColors.bold(lines[0]) : lines[0];
  const rest = lines.slice(1).map((l) => `    ${l}`);
  return [`${colorBadge} ${headline}`, ...rest].join('\n') + '\n';
}
