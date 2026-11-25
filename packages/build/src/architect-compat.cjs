'use strict';

const path = require('node:path');

const BuilderSymbol = Symbol.for('@angular-devkit/architect:builder');
const BuilderVersionSymbol = Symbol.for('@angular-devkit/architect:version');

function tryLoadRealArchitect() {
  const candidates = [
    () => {
      const cwdReq = require('node:module').createRequire(
        path.join(process.cwd(), 'package.json'),
      );
      return cwdReq('@angular-devkit/architect');
    },
    () => require('@angular-devkit/architect'),
  ];
  for (const load of candidates) {
    try {
      const mod = load();
      if (mod && typeof mod.createBuilder === 'function') {
        return mod;
      }
    } catch {
      // Fallback to lightweight compat descriptor
    }
  }
  return null;
}

function createCjsBuilder(handlerFn) {
  const realArchitect = tryLoadRealArchitect();
  if (realArchitect) {
    const wrapped = realArchitect.createBuilder(handlerFn);
    wrapped.execute = handlerFn;
    wrapped.default = wrapped;
    return wrapped;
  }

  const compat = {
    handler: handlerFn,
    execute: handlerFn,
    [BuilderSymbol]: true,
    [BuilderVersionSymbol]: '0.1900.0',
  };
  compat.default = compat;
  return compat;
}

module.exports = {
  BuilderSymbol,
  BuilderVersionSymbol,
  createCjsBuilder,
};
