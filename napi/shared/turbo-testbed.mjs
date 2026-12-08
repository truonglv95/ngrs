const TURBO_FACADE_SYM = Symbol.for('@ngrs/testing/turbo-compiler-facade');
const TURBO_PATCHED_SYM = Symbol.for('@ngrs/testing/turbo-patched');
const NGRS_APPLIED_SCOPE = Symbol.for('@ngrs/testing/applied-scope');
const NGRS_MODULE_SCOPE_CACHE = Symbol.for('@ngrs/testing/module-scope-cache');
const NGRS_SHALLOW_LOCK = Symbol.for('@ngrs/testing/shallow-lock');
const NGRS_SHALLOW_SPEC = Symbol.for('@ngrs/testing/shallow-spec');
const NGRS_TURBO_STATE = Symbol.for('@ngrs/testing/turbo-state');

function getGlobalTurboState() {
  let state = globalThis[NGRS_TURBO_STATE];
  if (!state) {
    state = {
      ngCore: null,
      coreTesting: null,
      noErrorsSchema: { name: 'no-errors-schema' },
      pendingShallowRestores: [],
      objectIds: new WeakMap(),
      nextObjectId: 1,
      graphSummaryCache: new WeakMap(),
      verifiedModuleScopeSigs: new Set(),
    };
    globalThis[NGRS_TURBO_STATE] = state;
  }
  return state;
}

function getObjectId(obj) {
  if (obj === null || (typeof obj !== 'object' && typeof obj !== 'function')) {
    return String(obj);
  }
  const state = getGlobalTurboState();
  let id = state.objectIds.get(obj);
  if (id === undefined) {
    id = state.nextObjectId++;
    state.objectIds.set(obj, id);
  }
  return id;
}

function flattenInto(arr, out) {
  if (!Array.isArray(arr)) return out;
  for (let i = 0; i < arr.length; i++) {
    const v = arr[i];
    if (Array.isArray(v)) {
      flattenInto(v, out);
    } else if (v !== undefined && v !== null) {
      out.push(v);
    }
  }
  return out;
}

function unwrapModuleType(item) {
  if (item && typeof item === 'object' && Object.hasOwn(item, 'ngModule')) {
    return item.ngModule;
  }
  return item;
}

function computeTestModuleScopeKey(declarations, imports, schemas) {
  const declList = flattenInto(declarations || [], []);
  const impList = flattenInto(imports || [], []);
  const schemaList = flattenInto(schemas || [], []);
  let key = 'd:';
  for (let i = 0; i < declList.length; i++) {
    if (i > 0) key += ',';
    key += getObjectId(declList[i]);
  }
  key += '|i:';
  for (let i = 0; i < impList.length; i++) {
    if (i > 0) key += ',';
    key += getObjectId(unwrapModuleType(impList[i]));
  }
  key += '|s:';
  for (let i = 0; i < schemaList.length; i++) {
    if (i > 0) key += ',';
    key += getObjectId(schemaList[i]);
  }
  return key;
}

class FallbackResourceLoader {
  get(url) {
    throw new Error(`No ResourceLoader implementation has been provided for ${url}.`);
  }
}

/**
 * Installs a zero-`eval` (`new Function`) Angular `ɵcompilerFacade` on `globalThis.ng` that:
 * 1. Compiles `RootScopeModule`, `DynamicTestModule`, `NgModule`s, `Injector`s, and 0-arg `Factory`
 *    functions directly in JS without building Output ASTs, source maps, or calling `new Function()`.
 * 2. Lazily loads `@angular/compiler` (~1.2 MB) ONLY if a test actually triggers template/directive
 *    JIT compilation (`TestBed.overrideTemplate`, `TestBed.overrideComponent`, or uncompiled classes).
 */
export function installTurboCompilerFacade(options = {}) {
  const nodePath = globalThis.process?.getBuiltinModule?.('node:path');
  const globalNg = (globalThis.ng ||= {});
  const existing = globalNg.ɵcompilerFacade;
  const incomingDirs = [
    ...(options.resolveFrom ? [options.resolveFrom] : []),
    ...(Array.isArray(options.searchDirs) ? options.searchDirs : []),
  ];
  if (existing && existing[TURBO_FACADE_SYM]) {
    if (typeof existing.__addResolveDir === 'function') {
      for (const d of incomingDirs) {
        if (d) existing.__addResolveDir(nodePath ? nodePath.resolve(d) : d);
      }
    }
    return existing;
  }

  let realFacade = existing && !existing[TURBO_FACADE_SYM] ? existing : null;
  const nodeModule = globalThis.process?.getBuiltinModule?.('node:module');
  const cwd = typeof globalThis.process?.cwd === 'function' ? globalThis.process.cwd() : '.';
  const searchDirs = [];
  for (const d of [...incomingDirs, cwd]) {
    if (!d) continue;
    const resolvedDir = nodePath ? nodePath.resolve(d) : d;
    if (!searchDirs.includes(resolvedDir)) {
      searchDirs.push(resolvedDir);
    }
  }

  function ensureRealCompilerFacade() {
    if (realFacade) return realFacade;
    const current = globalThis.ng?.ɵcompilerFacade;
    if (current && !current[TURBO_FACADE_SYM]) {
      realFacade = current;
      globalThis.ng.ɵcompilerFacade = turboFacade;
      return realFacade;
    }
    let lastErr = null;
    if (typeof nodeModule?.createRequire === 'function') {
      for (const dir of searchDirs) {
        try {
          const pkgAnchor = nodePath ? nodePath.join(dir, 'package.json') : `${dir}/package.json`;
          const req = nodeModule.createRequire(pkgAnchor);
          const compilerMod = req('@angular/compiler');
          if (typeof compilerMod?.CompilerFacadeImpl === 'function') {
            realFacade = new compilerMod.CompilerFacadeImpl();
            globalThis.ng.ɵcompilerFacade = turboFacade;
            return realFacade;
          }
          if (typeof compilerMod?.publishFacade === 'function') {
            const holder = {};
            compilerMod.publishFacade(holder);
            if (holder.ng?.ɵcompilerFacade) {
              realFacade = holder.ng.ɵcompilerFacade;
              globalThis.ng.ɵcompilerFacade = turboFacade;
              return realFacade;
            }
          }
          const loaded = globalThis.ng?.ɵcompilerFacade;
          if (loaded && !loaded[TURBO_FACADE_SYM]) {
            realFacade = loaded;
            globalThis.ng.ɵcompilerFacade = turboFacade;
            return realFacade;
          }
        } catch (err) {
          if (!lastErr || err?.code !== 'MODULE_NOT_FOUND') {
            lastErr = err;
          }
        }
      }
    }
    throw (
      lastErr ||
      new Error(
        `[@ngrs/testing] JIT compiler ('@angular/compiler') could not be loaded for TestBed override.`,
      )
    );
  }

  function buildFastFactory(env, Ctor, target, deps) {
    if (typeof Ctor !== 'function' || !env) return null;
    if (deps === null) {
      const getInherited = env['ɵɵgetInheritedFactory'];
      if (typeof getInherited !== 'function') return null;
      let baseFactory;
      return function NgrsFastInheritedFactory(t) {
        return (baseFactory ||= getInherited(Ctor))(t || Ctor);
      };
    }
    if (!Array.isArray(deps)) return null;
    if (deps.length === 0) {
      return function NgrsFastFactory(t) {
        return new (t || Ctor)();
      };
    }

    const isDirectiveTarget = target === 0 || target === 1 || target === 3;
    const injectFn = isDirectiveTarget ? env['ɵɵdirectiveInject'] : env['ɵɵinject'];
    const injectAttrFn = env['ɵɵinjectAttribute'];
    const specs = new Array(deps.length);
    for (let i = 0; i < deps.length; i++) {
      const dep = deps[i];
      if (!dep || dep.token === null || dep.token === undefined) {
        return null;
      }
      if (dep.attribute) {
        if (typeof dep.token !== 'string' || typeof injectAttrFn !== 'function') {
          return null;
        }
        specs[i] = { isAttr: true, token: dep.token, flags: 0 };
        continue;
      }
      if (typeof injectFn !== 'function') {
        return null;
      }
      let flags =
        (dep.host ? 1 : 0) |
        (dep.self ? 2 : 0) |
        (dep.skipSelf ? 4 : 0) |
        (dep.optional ? 8 : 0);
      if (target === 3) flags |= 16;
      specs[i] = { isAttr: false, token: dep.token, flags };
    }

    return function NgrsFastDepsFactory(t) {
      const args = new Array(specs.length);
      for (let i = 0; i < specs.length; i++) {
        const s = specs[i];
        args[i] = s.isAttr
          ? injectAttrFn(s.token)
          : s.flags !== 0
            ? injectFn(s.token, s.flags)
            : injectFn(s.token);
      }
      return new (t || Ctor)(...args);
    };
  }

  const turboFacade = {
    [TURBO_FACADE_SYM]: true,
    __addResolveDir(dir) {
      if (dir && !searchDirs.includes(dir)) {
        searchDirs.unshift(dir);
      }
    },
    FactoryTarget: {
      Directive: 0,
      Component: 1,
      Injectable: 2,
      Pipe: 3,
      NgModule: 4,
    },
    get ResourceLoader() {
      return realFacade ? realFacade.ResourceLoader : FallbackResourceLoader;
    },

    // Zero-eval direct Ivy runtime definitions (eliminates 6 `new Function()` calls per `it()`!)
    compileInjector(angularCoreEnv, _sourceMapUrl, facade) {
      const def = {};
      if (facade.providers && facade.providers.length > 0) {
        def.providers = facade.providers;
      }
      if (facade.imports && facade.imports.length > 0) {
        def.imports = facade.imports;
      }
      return angularCoreEnv['ɵɵdefineInjector'](def);
    },

    compileNgModule(angularCoreEnv, _sourceMapUrl, facade) {
      const def = { type: facade.type };
      if (facade.bootstrap && facade.bootstrap.length > 0) {
        def.bootstrap = facade.bootstrap;
      }
      if (facade.declarations && facade.declarations.length > 0) {
        def.declarations = facade.declarations;
      }
      if (facade.imports && facade.imports.length > 0) {
        def.imports = facade.imports;
      }
      if (facade.exports && facade.exports.length > 0) {
        def.exports = facade.exports;
      }
      if (facade.schemas && facade.schemas.length > 0) {
        def.schemas = facade.schemas;
      }
      if (facade.id != null) {
        def.id = facade.id;
        if (typeof angularCoreEnv['ɵɵregisterNgModuleType'] === 'function') {
          angularCoreEnv['ɵɵregisterNgModuleType'](facade.type, facade.id);
        }
      }
      return angularCoreEnv['ɵɵdefineNgModule'](def);
    },

    compileFactory(angularCoreEnv, sourceMapUrl, meta) {
      const fast = meta && buildFastFactory(angularCoreEnv, meta.type, meta.target, meta.deps);
      if (fast) return fast;
      return ensureRealCompilerFacade().compileFactory(angularCoreEnv, sourceMapUrl, meta);
    },

    // On-demand lazy JIT delegation for `TestBed.overrideTemplate` / `overrideComponent` / etc.
    compileComponent(env, url, facade) {
      return ensureRealCompilerFacade().compileComponent(env, url, facade);
    },
    compileComponentDeclaration(env, url, decl) {
      return ensureRealCompilerFacade().compileComponentDeclaration(env, url, decl);
    },
    compileDirective(env, url, facade) {
      return ensureRealCompilerFacade().compileDirective(env, url, facade);
    },
    compileDirectiveDeclaration(env, url, decl) {
      return ensureRealCompilerFacade().compileDirectiveDeclaration(env, url, decl);
    },
    compilePipe(env, url, facade) {
      return ensureRealCompilerFacade().compilePipe(env, url, facade);
    },
    compilePipeDeclaration(env, url, decl) {
      return ensureRealCompilerFacade().compilePipeDeclaration(env, url, decl);
    },
    compileInjectable(env, url, facade) {
      return ensureRealCompilerFacade().compileInjectable(env, url, facade);
    },
    compileInjectableDeclaration(env, url, decl) {
      if (
        decl &&
        decl.useClass === undefined &&
        decl.useFactory === undefined &&
        decl.useValue === undefined &&
        decl.useExisting === undefined &&
        typeof env['ɵɵdefineInjectable'] === 'function'
      ) {
        const Ctor = decl.type;
        if (decl.deps === undefined) {
          const def = {
            token: Ctor,
            factory: (t) => (typeof Ctor.ɵfac === 'function' ? Ctor.ɵfac(t) : new (t || Ctor)()),
          };
          if (decl.providedIn !== undefined) {
            def.providedIn = decl.providedIn;
          }
          return env['ɵɵdefineInjectable'](def);
        }
        const fast = buildFastFactory(env, Ctor, 2, decl.deps);
        if (fast) {
          const def = { token: Ctor, factory: fast };
          if (decl.providedIn !== undefined) {
            def.providedIn = decl.providedIn;
          }
          return env['ɵɵdefineInjectable'](def);
        }
      }
      return ensureRealCompilerFacade().compileInjectableDeclaration(env, url, decl);
    },
    compileInjectorDeclaration(env, _url, decl) {
      const def = {};
      if (decl?.providers && decl.providers.length > 0) {
        def.providers = decl.providers;
      }
      if (decl?.imports && decl.imports.length > 0) {
        def.imports = decl.imports;
      }
      return env['ɵɵdefineInjector'](def);
    },
    compileNgModuleDeclaration(env, _url, decl) {
      const def = { type: decl.type };
      if (typeof decl.bootstrap === 'function' || (Array.isArray(decl.bootstrap) && decl.bootstrap.length > 0)) {
        def.bootstrap = decl.bootstrap;
      }
      if (typeof decl.declarations === 'function' || (Array.isArray(decl.declarations) && decl.declarations.length > 0)) {
        def.declarations = decl.declarations;
      }
      if (typeof decl.imports === 'function' || (Array.isArray(decl.imports) && decl.imports.length > 0)) {
        def.imports = decl.imports;
      }
      if (typeof decl.exports === 'function' || (Array.isArray(decl.exports) && decl.exports.length > 0)) {
        def.exports = decl.exports;
      }
      if (Array.isArray(decl.schemas) && decl.schemas.length > 0) {
        def.schemas = decl.schemas;
      }
      if (decl.id != null) {
        def.id = decl.id;
        if (typeof env['ɵɵregisterNgModuleType'] === 'function') {
          env['ɵɵregisterNgModuleType'](decl.type, decl.id);
        }
      }
      return env['ɵɵdefineNgModule'](def);
    },
    compileService(env, url, facade) {
      return ensureRealCompilerFacade().compileService(env, url, facade);
    },
    compileServiceDeclaration(env, url, decl) {
      return ensureRealCompilerFacade().compileServiceDeclaration(env, url, decl);
    },
    compileFactoryDeclaration(env, url, meta) {
      const fast = meta && buildFastFactory(env, meta.type, meta.target, meta.deps);
      if (fast) return fast;
      return ensureRealCompilerFacade().compileFactoryDeclaration(env, url, meta);
    },
    createParseSourceSpan(kind, typeName, sourceUrl) {
      return ensureRealCompilerFacade().createParseSourceSpan(kind, typeName, sourceUrl);
    },
  };

  globalNg.ɵcompilerFacade = turboFacade;
  return turboFacade;
}

function buildDefsPackFromScope(scope, extraSchemas) {
  const dirDefs = [];
  if (scope?.compilation?.directives) {
    for (const dir of scope.compilation.directives) {
      const def = Object.hasOwn(dir, 'ɵcmp') ? dir.ɵcmp : dir.ɵdir;
      if (def) dirDefs.push(def);
    }
  }
  const pipeDefs = [];
  if (scope?.compilation?.pipes) {
    for (const pipe of scope.compilation.pipes) {
      if (pipe.ɵpipe) pipeDefs.push(pipe.ɵpipe);
    }
  }
  const schemas = extraSchemas ?? scope?.schemas ?? null;
  return {
    dirTypes: scope?.compilation?.directives ? Array.from(scope.compilation.directives) : [],
    pipeTypes: scope?.compilation?.pipes ? Array.from(scope.compilation.pipes) : [],
    dirDefs,
    pipeDefs,
    directiveDefsFn: () => dirDefs,
    pipeDefsFn: () => pipeDefs,
    schemas,
  };
}

function getMaterializedModuleDefsPack(moduleType, ngCore) {
  let cached = moduleType[NGRS_MODULE_SCOPE_CACHE];
  if (cached) return cached;
  const scope = ngCore.ɵtransitiveScopesFor(moduleType);
  cached = buildDefsPackFromScope(scope);
  moduleType[NGRS_MODULE_SCOPE_CACHE] = cached;
  return cached;
}

function applyShallowSpecToTypes(rawTypes, hostComponentType, spec) {
  const keepSet = spec.keep ? new Set(spec.keep) : null;
  const removeSet = spec.remove ? new Set(spec.remove) : null;
  const replaceMap = new Map(spec.replace || []);
  const stripDirectives = Boolean(spec.stripDirectives);
  const stripPipes = Boolean(spec.stripPipes);

  const nextTypes = [];
  const seen = new Set();
  const pushUnique = (t) => {
    if (t && !seen.has(t)) {
      seen.add(t);
      nextTypes.push(t);
    }
  };

  for (const orig of rawTypes) {
    if (!orig) continue;
    if (orig === hostComponentType) {
      pushUnique(orig);
      continue;
    }
    if (replaceMap.has(orig)) {
      pushUnique(replaceMap.get(orig));
      continue;
    }
    if (removeSet && removeSet.has(orig)) {
      continue;
    }
    if (keepSet && keepSet.has(orig)) {
      pushUnique(orig);
      continue;
    }
    if (keepSet) {
      // Explicit `keep` whitelist mode: drop anything not in `keep`
      continue;
    }
    const isComp = Boolean(Object.hasOwn(orig, 'ɵcmp') && orig.ɵcmp);
    const isDir = !isComp && Boolean(Object.hasOwn(orig, 'ɵdir') && orig.ɵdir);
    const isPipe = Boolean(Object.hasOwn(orig, 'ɵpipe') && orig.ɵpipe);

    if (isComp) {
      // Shallow mode strips child components by default!
      continue;
    }
    if (isDir && stripDirectives) {
      continue;
    }
    if (isPipe && stripPipes) {
      continue;
    }
    pushUnique(orig);
  }

  if (Array.isArray(spec.add)) {
    for (const added of spec.add) {
      pushUnique(added);
    }
  }
  return nextTypes;
}

function expandDependencyCandidateTypes(rawDeps, ngCore) {
  const out = [];
  const visited = new Set();
  const visit = (item) => {
    const unwrapped = unwrapModuleType(item);
    if (!unwrapped || visited.has(unwrapped)) return;
    visited.add(unwrapped);
    if (Array.isArray(unwrapped)) {
      for (const sub of unwrapped) visit(sub);
      return;
    }
    if (Object.hasOwn(unwrapped, 'ɵmod') && typeof ngCore?.ɵtransitiveScopesFor === 'function') {
      const scope = ngCore.ɵtransitiveScopesFor(unwrapped);
      for (const d of scope.exported?.directives || []) out.push(d);
      for (const p of scope.exported?.pipes || []) out.push(p);
      return;
    }
    out.push(unwrapped);
  };
  for (const dep of rawDeps) visit(dep);
  return out;
}

export function flushShallowRestores() {
  const state = getGlobalTurboState();
  while (state.pendingShallowRestores.length > 0) {
    const restore = state.pendingShallowRestores.pop();
    try {
      restore();
    } catch {}
  }
}

/**
 * Zero-JIT shallow component helper for BOTH Standalone and NgModule Angular components!
 * Strips child components (preserving pipes and attribute/structural directives by default, or
 * customizing via `keep`, `remove`, `replace`, `add`), injects `NO_ERRORS_SCHEMA`, and reuses
 * the Rust-AOT-compiled `ɵcmp.template` directly WITHOUT invoking `@angular/compiler` JIT!
 * Automatically restores the original `ɵcmp` definition in `afterEach` / `TestBed.resetTestingModule()`.
 *
 * @template T
 * @param {new (...args: any[]) => T} componentType
 * @param {{
 *   keep?: any[];
 *   remove?: any[];
 *   replace?: Array<[any, any]>;
 *   add?: any[];
 *   stripDirectives?: boolean;
 *   stripPipes?: boolean;
 * }} [options]
 */
export function shallowComponent(componentType, options = {}) {
  const compDef = componentType?.ɵcmp;
  if (!compDef) {
    throw new Error(
      `[shallowComponent] ${componentType?.name || 'Target'} does not have an Angular static ɵcmp definition.`,
    );
  }

  const state = getGlobalTurboState();
  const noErrorsSchema = state.ngCore?.NO_ERRORS_SCHEMA || state.noErrorsSchema;

  const origDependencies = compDef.dependencies;
  const origDirectiveDefs = compDef.directiveDefs;
  const origPipeDefs = compDef.pipeDefs;
  const origSchemas = compDef.schemas;
  const origTView = compDef.tView;
  const origAppliedScope = compDef[NGRS_APPLIED_SCOPE];

  state.pendingShallowRestores.push(() => {
    compDef.dependencies = origDependencies;
    compDef.directiveDefs = origDirectiveDefs;
    compDef.pipeDefs = origPipeDefs;
    compDef.schemas = origSchemas;
    compDef.tView = origTView;
    if (origAppliedScope !== undefined) {
      compDef[NGRS_APPLIED_SCOPE] = origAppliedScope;
    } else {
      delete compDef[NGRS_APPLIED_SCOPE];
    }
    delete compDef[NGRS_SHALLOW_LOCK];
    delete compDef[NGRS_SHALLOW_SPEC];
  });

  if (compDef.standalone) {
    const rawDeps =
      typeof origDependencies === 'function' ? origDependencies() : origDependencies || [];
    const expanded = expandDependencyCandidateTypes(rawDeps, state.ngCore);
    const filtered = applyShallowSpecToTypes(expanded, componentType, options);
    const dirDefs = filtered.map((t) => t.ɵcmp || t.ɵdir).filter(Boolean);
    const pipeDefs = filtered.map((t) => t.ɵpipe).filter(Boolean);

    compDef.dependencies = () => filtered;
    compDef.directiveDefs = () => dirDefs;
    compDef.pipeDefs = () => pipeDefs;
    compDef.schemas = [noErrorsSchema];
    compDef.tView = null;
    compDef[NGRS_SHALLOW_LOCK] = true;
  } else {
    // NgModule component: its scope may be applied during `finalize()` -> `applyTransitiveScopes()`
    compDef[NGRS_SHALLOW_LOCK] = true;
    compDef[NGRS_SHALLOW_SPEC] = options;
    compDef.schemas = [noErrorsSchema];
    compDef.tView = null;

    if (typeof origDirectiveDefs === 'function' || typeof origPipeDefs === 'function') {
      const currentDirs = (typeof origDirectiveDefs === 'function' ? origDirectiveDefs() : [])
        .map((d) => d?.type)
        .filter(Boolean);
      const currentPipes = (typeof origPipeDefs === 'function' ? origPipeDefs() : [])
        .map((p) => p?.type)
        .filter(Boolean);
      const filtered = applyShallowSpecToTypes(
        [...currentDirs, ...currentPipes],
        componentType,
        options,
      );
      const dirDefs = filtered.map((t) => t.ɵcmp || t.ɵdir).filter(Boolean);
      const pipeDefs = filtered.map((t) => t.ɵpipe).filter(Boolean);
      compDef.directiveDefs = () => dirDefs;
      compDef.pipeDefs = () => pipeDefs;
    }
  }

  return componentType;
}

/**
 * Installs the Turbo `TestBed` runtime optimizations onto `@angular/core` and `@angular/core/testing`:
 * 1. Global `WeakMap` cache on `ɵReflectionCapabilities.prototype.annotations` (eliminates O(N) decorator
 *    allocations per `it()` across `SharedModule` and Standalone dependency graphs).
 * 2. Static dependency graph memoization on `TestBedCompiler.prototype.queueTypesFromModulesArray`
 *    (O(1) `configureTestingModule` for Standalone trees & instant replay for NgModule graphs).
 * 3. `applyProviderOverrides` O(1) early-return when `providerOverridesByToken.size === 0`.
 * 4. NgModule `directiveDefs`/`pipeDefs` materialization + `TView` preservation across consecutive
 *    `it()` blocks when scope signature matches and zero metadata/provider overrides are active.
 * 5. Automatic `shallowComponent()` restoration on `TestBed.resetTestingModule()`.
 */
export function installTurboTestBed({ ngCore, coreTesting } = {}) {
  // Always ensure `globalThis.ng.ɵcompilerFacade` is wrapped by `TurboCompilerFacade` AFTER
  // `@angular/core/testing` has evaluated (since `@angular/core/testing` imports `@angular/compiler`,
  // whose `publishFacade()` would otherwise overwrite `globalThis.ng.ɵcompilerFacade` with slow `JitEvaluator`!).
  installTurboCompilerFacade();

  const state = getGlobalTurboState();
  if (ngCore) {
    state.ngCore = ngCore;
    if (ngCore.NO_ERRORS_SCHEMA) {
      state.noErrorsSchema = ngCore.NO_ERRORS_SCHEMA;
    }
  }
  if (coreTesting) {
    state.coreTesting = coreTesting;
  }

  // 1. Patch `ɵReflectionCapabilities.prototype.annotations` with reference-coherent WeakMap cache
  const Refl = ngCore?.ɵReflectionCapabilities;
  if (Refl?.prototype?.annotations && !Refl.prototype.annotations[TURBO_PATCHED_SYM]) {
    const origAnnotations = Refl.prototype.annotations;
    const reflCache = new WeakMap();
    const patchedAnnotations = function (typeOrFunc) {
      if (typeof typeOrFunc !== 'function') {
        return origAnnotations.call(this, typeOrFunc);
      }
      const decRef = typeOrFunc.decorators;
      const annRef = typeOrFunc.annotations;
      const symAnnRef = typeOrFunc.__annotations__;
      const protoRef = Object.getPrototypeOf(typeOrFunc);
      const hit = reflCache.get(typeOrFunc);
      if (
        hit &&
        hit.decRef === decRef &&
        hit.annRef === annRef &&
        hit.symAnnRef === symAnnRef &&
        hit.protoRef === protoRef
      ) {
        return hit.result;
      }
      const result = origAnnotations.call(this, typeOrFunc);
      reflCache.set(typeOrFunc, { decRef, annRef, symAnnRef, protoRef, result });
      return result;
    };
    patchedAnnotations[TURBO_PATCHED_SYM] = true;
    Refl.prototype.annotations = patchedAnnotations;
  }

  const testBed = coreTesting?.getTestBed?.() || coreTesting?.TestBed;
  if (!testBed) return;

  // 2. Hook `resetTestingModule` on TestBed prototype so `shallowComponent` always cleans up
  const testBedProto = Object.getPrototypeOf(testBed);
  if (testBedProto?.resetTestingModule && !testBedProto.resetTestingModule[TURBO_PATCHED_SYM]) {
    const origReset = testBedProto.resetTestingModule;
    const patchedReset = function (...args) {
      flushShallowRestores();
      return origReset.apply(this, args);
    };
    patchedReset[TURBO_PATCHED_SYM] = true;
    testBedProto.resetTestingModule = patchedReset;
  }

  // 3. Patch `TestBedCompiler.prototype` once `initTestEnvironment` has created `testBed._compiler`
  const compilerInstance = testBed._compiler;
  const compilerProto = compilerInstance ? Object.getPrototypeOf(compilerInstance) : null;
  if (!compilerProto || compilerProto[TURBO_PATCHED_SYM]) {
    return;
  }
  compilerProto[TURBO_PATCHED_SYM] = true;

  const { graphSummaryCache } = state;

  function markCompilerOverridden(compiler, targetType) {
    compiler.__ngrsHasOverrides = true;
    if (typeof targetType === 'function') {
      graphSummaryCache.delete(targetType);
      if (targetType.ɵcmp) {
        delete targetType.ɵcmp[NGRS_APPLIED_SCOPE];
      }
      delete targetType[NGRS_MODULE_SCOPE_CACHE];
    }
    if (compiler.__ngrsDeferredSummaries?.length) {
      for (const sum of compiler.__ngrsDeferredSummaries) {
        for (const c of sum.seenComps) compiler.seenComponents?.add?.(c);
        for (const d of sum.seenDirs) compiler.seenDirectives?.add?.(d);
      }
      compiler.__ngrsDeferredSummaries = null;
    }
    // Ensure any warm `tView` on seen/scoped components is invalidated & saved for cleanup
    if (compiler.seenComponents) {
      for (const c of compiler.seenComponents) {
        if (c?.ɵcmp?.tView != null) {
          compiler.storeFieldOfDefOnType?.(c, 'ɵcmp', 'tView');
          c.ɵcmp.tView = null;
          delete c.ɵcmp[NGRS_APPLIED_SCOPE];
        }
      }
    }
    if (compiler.componentToModuleScope) {
      for (const c of compiler.componentToModuleScope.keys()) {
        if (c?.ɵcmp?.tView != null) {
          compiler.storeFieldOfDefOnType?.(c, 'ɵcmp', 'tView');
          c.ɵcmp.tView = null;
          delete c.ɵcmp[NGRS_APPLIED_SCOPE];
        }
      }
    }
  }

  for (const methodName of [
    'overrideModule',
    'overrideComponent',
    'overrideDirective',
    'overridePipe',
    'overrideProvider',
    'overrideTemplateUsingTestingModule',
  ]) {
    if (typeof compilerProto[methodName] === 'function') {
      const origMethod = compilerProto[methodName];
      compilerProto[methodName] = function (firstArg, ...rest) {
        markCompilerOverridden(this, firstArg);
        return origMethod.call(this, firstArg, ...rest);
      };
    }
  }

  // 3a. O(1) guard on `applyProviderOverrides` when no `overrideProvider` calls exist
  if (typeof compilerProto.applyProviderOverrides === 'function') {
    const origApplyProviderOverrides = compilerProto.applyProviderOverrides;
    compilerProto.applyProviderOverrides = function () {
      if (this.providerOverridesByToken && this.providerOverridesByToken.size === 0) {
        this.seenComponents?.clear?.();
        this.seenDirectives?.clear?.();
        this.__ngrsDeferredSummaries = null;
        return;
      }
      if (this.__ngrsDeferredSummaries?.length) {
        for (const sum of this.__ngrsDeferredSummaries) {
          for (const c of sum.seenComps) this.seenComponents?.add?.(c);
          for (const d of sum.seenDirs) this.seenDirectives?.add?.(d);
        }
        this.__ngrsDeferredSummaries = null;
      }
      if (this.seenComponents) {
        for (const c of this.seenComponents) {
          if (c?.ɵcmp?.tView != null) {
            this.storeFieldOfDefOnType?.(c, 'ɵcmp', 'tView');
            c.ɵcmp.tView = null;
            delete c.ɵcmp[NGRS_APPLIED_SCOPE];
          }
        }
      }
      return origApplyProviderOverrides.call(this);
    };
  }

  // 3b. Memoize static dependency graph traversal in `queueTypesFromModulesArray`
  if (typeof compilerProto.queueTypesFromModulesArray === 'function') {
    const origQueueTypes = compilerProto.queueTypesFromModulesArray;
    compilerProto.queueTypesFromModulesArray = function (arr) {
      if (
        this.__ngrsHasOverrides ||
        (this.overriddenModules && this.overriddenModules.size > 0) ||
        !Array.isArray(arr) ||
        !this.componentToModuleScope ||
        !this.seenComponents ||
        !this.seenDirectives
      ) {
        return origQueueTypes.call(this, arr);
      }

      const flatItems = flattenInto(arr, []);
      for (let i = 0; i < flatItems.length; i++) {
        const rawItem = flatItems[i];
        const target = unwrapModuleType(rawItem);
        if (typeof target !== 'function') {
          origQueueTypes.call(this, [rawItem]);
          continue;
        }

        const cached = graphSummaryCache.get(target);
        if (cached) {
          if (cached.passthrough) {
            origQueueTypes.call(this, [rawItem]);
          } else {
            const scopedPairs = cached.scopedPairs;
            for (let j = 0; j < scopedPairs.length; j++) {
              const [comp, mod] = scopedPairs[j];
              const existing = this.componentToModuleScope.get(comp);
              if (existing === undefined || existing === 0) {
                this.componentToModuleScope.set(comp, mod);
              }
            }
            (this.__ngrsDeferredSummaries ||= []).push(cached);
          }
          continue;
        }

        const canRecord =
          this.pendingComponents?.size === 0 &&
          this.pendingDirectives?.size === 0 &&
          this.pendingPipes?.size === 0 &&
          this.componentsWithAsyncMetadata?.size === 0;

        if (!canRecord) {
          origQueueTypes.call(this, [rawItem]);
          continue;
        }

        const prevScope = new Map(this.componentToModuleScope);
        const prevComps = new Set(this.seenComponents);
        const prevDirs = new Set(this.seenDirectives);

        origQueueTypes.call(this, [rawItem]);

        const hasJitOrAsync =
          this.pendingComponents?.size > 0 ||
          this.pendingDirectives?.size > 0 ||
          this.pendingPipes?.size > 0 ||
          this.componentsWithAsyncMetadata?.size > 0;

        if (hasJitOrAsync) {
          graphSummaryCache.set(target, { passthrough: true });
        } else {
          const scopedPairs = [];
          for (const [comp, mod] of this.componentToModuleScope.entries()) {
            if (mod !== null && typeof mod === 'function' && prevScope.get(comp) !== mod) {
              scopedPairs.push([comp, mod]);
            }
          }
          const seenComps = [];
          for (const c of this.seenComponents) {
            if (!prevComps.has(c)) seenComps.push(c);
          }
          const seenDirs = [];
          for (const d of this.seenDirectives) {
            if (!prevDirs.has(d)) seenDirs.push(d);
          }
          graphSummaryCache.set(target, {
            passthrough: false,
            scopedPairs,
            seenComps,
            seenDirs,
          });
        }
      }
    };
  }

  // 3c. NgModule Scope Materialization & `TView` Preservation in `applyTransitiveScopes`
  if (
    typeof compilerProto.applyTransitiveScopes === 'function' &&
    typeof ngCore?.ɵtransitiveScopesFor === 'function'
  ) {
    const origApplyTransitiveScopes = compilerProto.applyTransitiveScopes;
    compilerProto.applyTransitiveScopes = function () {
      if (
        this.__ngrsHasOverrides ||
        (this.overriddenModules && this.overriddenModules.size > 0) ||
        (this.providerOverridesByToken && this.providerOverridesByToken.size > 0) ||
        !this.componentToModuleScope
      ) {
        return origApplyTransitiveScopes.call(this);
      }

      if (this.componentToModuleScope.size === 0) {
        return;
      }

      for (const modType of this.componentToModuleScope.values()) {
        // TestingModuleOverride.OVERRIDE_TEMPLATE === 1
        if (modType === 1) {
          return origApplyTransitiveScopes.call(this);
        }
      }

      let testModuleSig = null;
      let testModulePack = null;

      for (const [componentType, moduleType] of this.componentToModuleScope.entries()) {
        if (moduleType === null) continue;
        const compDef = componentType?.ɵcmp;
        if (!compDef) continue;

        // Handle `shallowComponent()` on NgModule-declared components!
        if (compDef[NGRS_SHALLOW_LOCK]) {
          const spec = compDef[NGRS_SHALLOW_SPEC];
          if (spec) {
            const basePack =
              typeof moduleType === 'function'
                ? getMaterializedModuleDefsPack(moduleType, ngCore)
                : (testModulePack ||= buildDefsPackFromScope(
                    ngCore.ɵtransitiveScopesFor(this.testModuleType),
                  ));
            const filtered = applyShallowSpecToTypes(
              [...basePack.dirTypes, ...basePack.pipeTypes],
              componentType,
              spec,
            );
            const dirDefs = filtered.map((t) => t.ɵcmp || t.ɵdir).filter(Boolean);
            const pipeDefs = filtered.map((t) => t.ɵpipe).filter(Boolean);
            compDef.directiveDefs = () => dirDefs;
            compDef.pipeDefs = () => pipeDefs;
            compDef.schemas = [state.noErrorsSchema];
            compDef.tView = null;
          }
          continue;
        }

        if (typeof moduleType === 'function') {
          if (compDef[NGRS_APPLIED_SCOPE] === moduleType) {
            // Scope AND `tView` are already warm & valid for this imported NgModule!
            continue;
          }
          const pack = getMaterializedModuleDefsPack(moduleType, ngCore);
          compDef.directiveDefs = pack.directiveDefsFn;
          compDef.pipeDefs = pack.pipeDefsFn;
          compDef.schemas = pack.schemas;
          compDef.tView = null;
          compDef[NGRS_APPLIED_SCOPE] = moduleType;
        } else if (moduleType === 0) {
          // TestingModuleOverride.DECLARATION
          if (testModuleSig === null) {
            testModuleSig = computeTestModuleScopeKey(
              this.declarations,
              this.imports,
              this.schemas,
            );
          }
          if (compDef[NGRS_APPLIED_SCOPE] === testModuleSig) {
            // Identical `declarations` + `imports` + `schemas` as previous `it()` — keep `tView` warm!
            continue;
          }
          if (testModulePack === null) {
            testModulePack = buildDefsPackFromScope(
              ngCore.ɵtransitiveScopesFor(this.testModuleType),
            );
          }
          compDef.directiveDefs = testModulePack.directiveDefsFn;
          compDef.pipeDefs = testModulePack.pipeDefsFn;
          compDef.schemas = testModulePack.schemas;
          compDef.tView = null;
          compDef[NGRS_APPLIED_SCOPE] = testModuleSig;
        }
      }

      this.componentToModuleScope.clear();
    };
  }

  // 3d. Skip redundant O(Entire-NgModule-Tree) `verifySemanticsOfNgModuleDef` re-walks in
  // `compileTestModule` once the exact `(declarations, imports, schemas)` signature has already
  // been verified on the first `it()` run!
  if (typeof compilerProto.compileTestModule === 'function') {
    const origCompileTestModule = compilerProto.compileTestModule;
    compilerProto.compileTestModule = function () {
      if (
        this.__ngrsHasOverrides ||
        (this.overriddenModules && this.overriddenModules.size > 0) ||
        (this.providerOverridesByToken && this.providerOverridesByToken.size > 0) ||
        !globalThis.ngDevMode
      ) {
        return origCompileTestModule.call(this);
      }
      const sig = computeTestModuleScopeKey(this.declarations, this.imports, this.schemas);
      if (!state.verifiedModuleScopeSigs.has(sig)) {
        const res = origCompileTestModule.call(this);
        // Trigger `ɵmod` & `ɵinj` getters eagerly while `ngDevMode` is true so full semantic verification runs once
        void this.testModuleType?.ɵmod;
        void this.testModuleType?.ɵinj;
        state.verifiedModuleScopeSigs.add(sig);
        return res;
      }
      const prevDevMode = globalThis.ngDevMode;
      globalThis.ngDevMode = false;
      try {
        const res = origCompileTestModule.call(this);
        void this.testModuleType?.ɵmod;
        void this.testModuleType?.ɵinj;
        return res;
      } finally {
        globalThis.ngDevMode = prevDevMode;
      }
    };
  }
}
