'use strict';

let esmConfig = null;
try {
  esmConfig = require('./config.mjs');
} catch {
  // Node 18 fallback for pure synchronous config helpers (`withNativeFederation`, `shareAll`, `share`)
}

const FALLBACK_SKIP_LIST = [
  'rxjs/ajax',
  'rxjs/fetch',
  'rxjs/testing',
  'rxjs/webSocket',
  '@angular/common/locales',
  '@angular/common/upgrade',
  '@angular/core/testing',
  '@angular/common/testing',
  '@angular/router/testing',
  '@angular/forms/testing',
  '@angular/platform-browser/testing',
  '@angular/compiler',
  '@angular/compiler-cli',
  '@angular/cli',
  '@angular/build',
  '@angular-devkit/',
  '@schematics/',
  '@ngrs/',
  '@nx/',
  '@types/',
  'zone.js',
  'typescript',
  'vite',
  'vitest',
  'rolldown',
  'esbuild',
  'sass',
  'sass-embedded',
  'tailwindcss',
  'postcss',
  'autoprefixer',
  'happy-dom',
  'jsdom',
];

function share(mapping = {}) {
  return mapping;
}

function shareAll(options = {}) {
  return {
    __shareAll__: true,
    singleton: options.singleton ?? true,
    strictVersion: options.strictVersion ?? true,
    requiredVersion: options.requiredVersion || 'auto',
    includeSecondaries: options.includeSecondaries ?? true,
  };
}

function withNativeFederation(config = {}) {
  if (esmConfig?.withNativeFederation) {
    return esmConfig.withNativeFederation(config);
  }
  const normalizedRemotes = [];
  if (Array.isArray(config.remotes)) {
    for (const r of config.remotes) {
      if (typeof r === 'string' && r) normalizedRemotes.push(r);
      else if (Array.isArray(r) && typeof r[0] === 'string' && r[0]) normalizedRemotes.push(r[0]);
    }
  } else if (config.remotes && typeof config.remotes === 'object') {
    normalizedRemotes.push(...Object.keys(config.remotes));
  }
  return {
    name: config.name || '',
    remotes: normalizedRemotes,
    exposes: { ...(config.exposes || {}) },
    shared: config.shared || shareAll(),
    sharedMappings: config.sharedMappings ?? false,
    skip: [...FALLBACK_SKIP_LIST, ...(Array.isArray(config.skip) ? config.skip : [])],
    features: {
      ignoreUnusedDeps: Boolean(config.features?.ignoreUnusedDeps ?? false),
      ...(config.features || {}),
    },
  };
}

module.exports = esmConfig || {
  DEFAULT_SKIP_LIST: FALLBACK_SKIP_LIST,
  share,
  shareAll,
  withNativeFederation,
};
