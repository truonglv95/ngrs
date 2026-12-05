// CJS bridge for Node / Angular CLI configs
let cached = null;
module.exports = new Proxy(
  {},
  {
    get(_target, prop) {
      if (prop === '__esModule') return true;
      return (...args) => {
        if (!cached) {
          throw new Error(
            'Use ESM federation.config.mjs (`import { withNativeFederation, shareAll } from "@ngrs/module-federation/config"`) or async import().',
          );
        }
        return cached[prop](...args);
      };
    },
  },
);
