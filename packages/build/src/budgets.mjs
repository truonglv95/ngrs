export const BYTES_IN_KILOBYTE = 1000;

/**
 * Formats byte counts using Angular CLI's `formatSize` decimal KB/MB/GB convention.
 */
export function formatSize(bytes) {
  if (bytes <= 0) {
    return '0 bytes';
  }
  const abbreviations = ['bytes', 'kB', 'MB', 'GB'];
  const index = Math.min(
    Math.floor(Math.log(bytes) / Math.log(BYTES_IN_KILOBYTE)),
    abbreviations.length - 1,
  );
  if (index === 0) {
    return `${bytes} ${abbreviations[index]}`;
  }
  const value = bytes / BYTES_IN_KILOBYTE ** index;
  return `${value.toFixed(2)} ${abbreviations[index]}`;
}

/**
 * Parses Angular budget size strings (`"500kB"`, `"1MB"`, `"2kb"`, `"10%"`, `"4096"`), mirroring
 * `calculateBytes` in `@angular/build/src/utils/bundle-calculator.ts`.
 */
export function calculateBytes(input, baseline, factor = 1) {
  const matches = String(input)
    .trim()
    .match(/^(\d+(?:\.\d+)?)[ \t]*(%|[kmg]?b)?$/i);
  if (!matches) {
    return Number.NaN;
  }

  const baselineBytes = (baseline && calculateBytes(baseline)) || 0;
  let value = Number(matches[1]);
  const unit = matches[2]?.toLowerCase();

  switch (unit) {
    case '%':
      value = (baselineBytes * value) / 100;
      break;
    case 'kb':
      value *= BYTES_IN_KILOBYTE;
      break;
    case 'mb':
      value *= BYTES_IN_KILOBYTE * BYTES_IN_KILOBYTE;
      break;
    case 'gb':
      value *= BYTES_IN_KILOBYTE * BYTES_IN_KILOBYTE * BYTES_IN_KILOBYTE;
      break;
    default:
      break;
  }

  if (baselineBytes === 0) {
    return value;
  }
  return baselineBytes + value * factor;
}

function* calculateThresholds(budget) {
  if (budget.maximumWarning) {
    yield {
      limit: calculateBytes(budget.maximumWarning, budget.baseline, 1),
      type: 'maximum',
      severity: 'warning',
    };
  }
  if (budget.maximumError) {
    yield {
      limit: calculateBytes(budget.maximumError, budget.baseline, 1),
      type: 'maximum',
      severity: 'error',
    };
  }
  if (budget.minimumWarning) {
    yield {
      limit: calculateBytes(budget.minimumWarning, budget.baseline, -1),
      type: 'minimum',
      severity: 'warning',
    };
  }
  if (budget.minimumError) {
    yield {
      limit: calculateBytes(budget.minimumError, budget.baseline, -1),
      type: 'minimum',
      severity: 'error',
    };
  }
  if (budget.warning) {
    yield {
      limit: calculateBytes(budget.warning, budget.baseline, -1),
      type: 'minimum',
      severity: 'warning',
    };
    yield {
      limit: calculateBytes(budget.warning, budget.baseline, 1),
      type: 'maximum',
      severity: 'warning',
    };
  }
  if (budget.error) {
    yield {
      limit: calculateBytes(budget.error, budget.baseline, -1),
      type: 'minimum',
      severity: 'error',
    };
    yield {
      limit: calculateBytes(budget.error, budget.baseline, 1),
      type: 'maximum',
      severity: 'error',
    };
  }
}

function calculateSizesForBudget(budget, stats) {
  const chunks = stats.chunks || [];
  const assets = stats.assets || [];
  const assetSizeMap = new Map(assets.map((a) => [a.name, a.size]));

  const sumChunkFiles = (chunk) =>
    (chunk.files || [])
      .filter((f) => !f.endsWith('.map'))
      .reduce((acc, f) => acc + (assetSizeMap.get(f) ?? 0), 0);

  switch (budget.type) {
    case 'initial': {
      const size = chunks
        .filter((c) => c.initial)
        .reduce((acc, c) => acc + sumChunkFiles(c), 0);
      return [{ size, label: 'bundle initial' }];
    }
    case 'bundle': {
      if (!budget.name) return [];
      const size = chunks
        .filter((c) => c.names?.includes(budget.name))
        .reduce((acc, c) => acc + sumChunkFiles(c), 0);
      return [{ size, label: budget.name }];
    }
    case 'allScript': {
      const size = assets
        .filter((a) => !a.componentStyle && /\.[cm]?js$/.test(a.name))
        .reduce((acc, a) => acc + a.size, 0);
      return [{ size, label: 'total scripts' }];
    }
    case 'all': {
      const size = assets
        .filter((a) => !a.name.endsWith('.map') && !a.componentStyle)
        .reduce((acc, a) => acc + a.size, 0);
      return [{ size, label: 'total' }];
    }
    case 'anyScript': {
      return assets
        .filter((a) => !a.componentStyle && /\.[cm]?js$/.test(a.name))
        .map((a) => ({ size: a.size, label: a.name }));
    }
    case 'any': {
      return assets
        .filter((a) => !a.name.endsWith('.map') && !a.componentStyle)
        .map((a) => ({ size: a.size, label: a.name }));
    }
    case 'anyComponentStyle': {
      return assets
        .filter((a) => a.componentStyle)
        .map((a) => ({ size: a.size, label: a.name }));
    }
    default:
      return [];
  }
}

/**
 * Evaluates Angular `budgets` (`initial`, `anyComponentStyle`, `any`, `anyScript`, `all`,
 * `allScript`, `bundle`) against build output stats, returning warnings and errors.
 */
export function checkBudgets(budgets, stats) {
  if (!budgets?.length) {
    return [];
  }

  const results = [];
  for (const budget of budgets) {
    const sizes = calculateSizesForBudget(budget, stats);
    const thresholds = [...calculateThresholds(budget)];
    for (const { size, label } of sizes) {
      for (const threshold of thresholds) {
        if (Number.isNaN(threshold.limit)) continue;
        if (threshold.type === 'maximum' && size > threshold.limit) {
          const diff = formatSize(size - threshold.limit);
          results.push({
            severity: threshold.severity,
            label,
            message: `${label} exceeded maximum budget. Budget ${formatSize(
              threshold.limit,
            )} was not met by ${diff} with a total of ${formatSize(size)}.`,
          });
        } else if (threshold.type === 'minimum' && size < threshold.limit) {
          const diff = formatSize(threshold.limit - size);
          results.push({
            severity: threshold.severity,
            label,
            message: `${label} failed to meet minimum budget. Budget ${formatSize(
              threshold.limit,
            )} was not met by ${diff} with a total of ${formatSize(size)}.`,
          });
        }
      }
    }
  }

  return results;
}
