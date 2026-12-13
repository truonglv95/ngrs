/**
 * Shared package export conditions resolver for `@ngrs/build` (`application`, `dev-server`, and `unit-test`),
 * mirroring `@angular/build/src/utils/resolve-conditions.ts` 1:1.
 */

/**
 * Returns the package export conditions used to resolve packages for a build.
 *
 * @param {{
 *   platform?: 'browser' | 'node';
 *   frameworkVersion?: string;
 *   customConditions?: readonly string[];
 *   optimization: boolean;
 * }} options
 * @returns {string[]}
 */
export function getPackageConditions(options) {
  const conditions = [
    // Required to support rxjs 7.x which will use es5 code if this condition is not present
    'es2015',
    'es2020',
  ];

  if (options.frameworkVersion) {
    conditions.push(`angular:linked-${options.frameworkVersion}`);
  }

  if (options.platform) {
    conditions.push(options.platform);
  }

  if (options.customConditions) {
    conditions.push(...options.customConditions);
  } else {
    conditions.push('module', options.optimization ? 'production' : 'development');
  }

  return conditions;
}

/**
 * Returns the browser and server package resolution conditions for the dev server,
 * matching those of the application build (`@angular/build/src/builders/dev-server/vite/server.ts`).
 *
 * @param {{
 *   conditions?: readonly string[];
 *   optimization?: boolean | { scripts?: boolean };
 *   ssr?: boolean | { entry?: string; platform?: string };
 * }} browserOptions
 * @returns {{ browser: string[]; server: string[] }}
 */
export function getDevServerConditions(browserOptions = {}) {
  const scriptsOpt =
    typeof browserOptions.optimization === 'boolean'
      ? browserOptions.optimization
      : typeof browserOptions.optimization === 'object' && browserOptions.optimization !== null
        ? Boolean(browserOptions.optimization.scripts ?? true)
        : true;
  const base = {
    customConditions: Array.isArray(browserOptions.conditions)
      ? browserOptions.conditions
      : undefined,
    optimization: scriptsOpt,
  };
  const isNeutralServer =
    typeof browserOptions.ssr === 'object' &&
    browserOptions.ssr !== null &&
    browserOptions.ssr.platform === 'neutral';

  return {
    browser: getPackageConditions({ ...base, platform: 'browser' }),
    server: getPackageConditions({ ...base, platform: isNeutralServer ? undefined : 'node' }),
  };
}

/**
 * Creates a Vite `post` config plugin for Vitest (`@ngrs/build:unit-test`) that replaces Vite's
 * concatenated client & SSR conditions with the build target's package resolution conditions
 * (including honoring `conditions: []` to omit default `module` and `development` conditions).
 *
 * @param {readonly string[] | undefined} customConditions
 * @param {boolean} browser
 */
export function createVitestPackageConditionsPlugin(customConditions, browser = false) {
  const optimization = false;
  const normalizedCustom = Array.isArray(customConditions) ? customConditions : undefined;

  return {
    name: 'angular:vitest-package-conditions',
    enforce: 'post',
    config: {
      order: 'post',
      handler(config) {
        const isBrowserMode = Boolean(browser || config?.test?.browser?.enabled);
        config.resolve ??= {};
        config.resolve.conditions = getPackageConditions({
          platform: isBrowserMode ? 'browser' : 'node',
          customConditions: normalizedCustom,
          optimization,
        });

        config.environments ??= {};
        const ssr = (config.environments.ssr ??= {});
        ssr.resolve ??= {};
        ssr.resolve.conditions = getPackageConditions({
          platform: 'node',
          customConditions: normalizedCustom,
          optimization,
        });
      },
    },
  };
}
