import fs from 'node:fs';
import path from 'node:path';
import * as viteNamespace from 'vite';
import {
  invalidateCompilerBatchCache,
  invalidateOwnerModules,
  isInlineComponentHmrCompatible,
} from './hmr-utils.mjs';
import { SASS_FILE_RE, stripQueryAndHash, toPosixPath } from './sass-interceptor.mjs';

export const supportsEnvironmentHotUpdate = 'DevEnvironment' in viteNamespace;
export const TS_FILE_RE = /\.[cm]?tsx?$/;
export const DTS_FILE_RE = /\.d\.[cm]?ts$/;
const RESOURCE_FILE_RE = /\.(?:html?|svg|css|scss|sass|less)$/i;

export async function syncOnDiskChangesForTs(state, tsAbsPath, server) {
  return state.withCompilerLock(async () => {
    const { changedTs, changedResources } = state.collectChangedDepsOnDisk(tsAbsPath);
    if (!changedTs && changedResources.length === 0) {
      return false;
    }

    const scssTargets = changedResources.filter((r) => SASS_FILE_RE.test(r));
    if (scssTargets.length > 0) {
      const overrides = await state.preprocessComponentStyles(scssTargets);
      if (overrides.length > 0) {
        state.compiler.setResourceOverrides(overrides);
      }
    }

    const rebuildTargets = [...(changedTs ? [tsAbsPath] : []), ...changedResources];
    invalidateCompilerBatchCache(state.compiler);
    const rebuildResult = state.compiler.rebuild(rebuildTargets);
    state.surfaceDiagnostics(rebuildResult.diagnostics, null, server);

    state.recordSnapshot(tsAbsPath);
    for (const r of changedResources) {
      state.recordSnapshot(r);
      const partials = state.componentStyleToPartials.get(r);
      if (partials) {
        for (const p of partials) {
          state.recordSnapshot(p);
        }
      }
    }

    for (const hmrId of state.compiler.getHmrIdsForFile(tsAbsPath)) {
      const updateCode = state.compiler.getHmrUpdateModule(hmrId);
      if (updateCode) {
        state.activeHmrUpdates.set(hmrId, updateCode);
      }
    }

    if (server) {
      invalidateOwnerModules(server, [tsAbsPath]);
    }
    return true;
  });
}

async function runWithDevServerRebuild(options, info, action) {
  if (typeof options.wrapDevServerRebuild === 'function') {
    return options.wrapDevServerRebuild(info, action);
  }
  return action();
}

export async function processHotUpdate(state, ctx) {
  return state.withCompilerLock(() => processHotUpdateUnlocked(state, ctx));
}

async function processHotUpdateUnlocked(state, ctx) {
  const { options } = state;
  if (!state.compiler && state.compilerReadyPromise) {
    await state.compilerReadyPromise;
  }
  if (!state.compiler || ctx.type === 'delete') {
    return undefined;
  }
  state.hasSeenHotUpdate = true;
  const compiler = state.compiler;
  const cleanFile = stripQueryAndHash(ctx.file);
  const candidates = state.resolveWorkspaceFileCandidates(cleanFile);
  const normFile = toPosixPath(path.resolve(cleanFile));
  if (normFile.includes('/node_modules/') || DTS_FILE_RE.test(normFile)) {
    return undefined;
  }

  const isTsChange = TS_FILE_RE.test(normFile);
  const isResourceChange = RESOURCE_FILE_RE.test(normFile);
  const isTsconfigChange =
    normFile.endsWith('/tsconfig.json') || /tsconfig.*\.json$/i.test(path.basename(normFile));

  if (!isTsChange && !isResourceChange && !isTsconfigChange) {
    return undefined;
  }

  // 1. External component resource (.html / .css / .scss / .sass + SCSS partials)
  if (isResourceChange && !isTsChange) {
    let matchedResourceFile = cleanFile;
    let directOwners = [];
    for (const cand of candidates) {
      const owners = compiler.getAffectedComponentsForResource(cand);
      if (owners.length > 0) {
        directOwners = owners;
        matchedResourceFile = cand;
        break;
      }
    }
    const matchedNormFile = toPosixPath(path.resolve(state.workspaceRoot, matchedResourceFile));
    const affectedStylePaths = new Set();

    if (SASS_FILE_RE.test(normFile)) {
      if (directOwners.length > 0) {
        affectedStylePaths.add(matchedNormFile);
      }
      for (const cand of candidates) {
        const dependentStyles = state.partialToComponentStyles.get(toPosixPath(cand));
        if (dependentStyles) {
          for (const depStyle of dependentStyles) {
            affectedStylePaths.add(depStyle);
          }
        }
      }
    }

    const rebuildTargets =
      affectedStylePaths.size > 0
        ? [...affectedStylePaths]
        : directOwners.length > 0
          ? [matchedResourceFile]
          : [];

    if (rebuildTargets.length === 0) {
      if (/\.(?:css|scss|sass|less)$/i.test(normFile)) {
        if (state.isUnchangedOrStaleStartupFile(normFile)) {
          return undefined;
        }
        state.recordSnapshot(cleanFile);
        const { styleEvent, prepared } = await runWithDevServerRebuild(
          options,
          { file: cleanFile, kind: 'style' },
          async () => {
            const styleStart = performance.now();
            const ev = {
              kind: 'style-update',
              file: cleanFile,
              durationMs: 0,
              hasErrors: false,
            };
            const prep = await options.prepareDevServerUpdate?.(ev);
            ev.durationMs = performance.now() - styleStart;
            if (prep && typeof prep === 'object' && 'hasErrors' in prep) {
              ev.hasErrors = Boolean(prep.hasErrors);
            }
            return { styleEvent: ev, prepared: prep };
          },
        );
        await options.onDevServerUpdate?.(styleEvent, prepared);
        if (styleEvent.hasErrors || options.devServerControlsReload) {
          return [];
        }
      }
      return undefined;
    }

    const isStylesheetFile = /\.(?:css|scss|sass|less)$/i.test(normFile);
    const isHtmlTemplateFile = /\.html?$/i.test(normFile);
    const passthroughCssSet = new Set();
    if (isStylesheetFile) {
      for (const m of ctx.modules || []) {
        if (m.type === 'css' || Boolean(m.isSelfAccepting)) {
          passthroughCssSet.add(m);
        } else if (m.type === 'asset' && m.importers) {
          let hasGlobalCssImporter = false;
          for (const imp of m.importers) {
            if (imp.type === 'css' || Boolean(imp.isSelfAccepting)) {
              passthroughCssSet.add(imp);
              hasGlobalCssImporter = true;
            }
          }
          if (hasGlobalCssImporter) {
            try {
              ctx.server?.moduleGraph?.invalidateModule?.(m);
            } catch {}
            try {
              ctx.server?.environments?.client?.moduleGraph?.invalidateModule?.(m);
            } catch {}
          }
        }
      }
    }
    const passthroughCssMods = [...passthroughCssSet];

    if (state.isUnchangedOrStaleStartupFile(matchedNormFile)) {
      if (supportsEnvironmentHotUpdate && isHtmlTemplateFile && passthroughCssMods.length === 0) {
        state.pendingHandledComponentHtmlCount++;
      }
      return passthroughCssMods;
    }

    const resourceOutcome = await runWithDevServerRebuild(
      options,
      { file: matchedResourceFile, kind: 'resource' },
      async () => {
        const resourceRebuildStart = performance.now();
        if (affectedStylePaths.size > 0) {
          try {
            try {
              if (fs.statSync(cleanFile).size === 0) {
                await new Promise((r) => setTimeout(r, 25));
              }
            } catch {}
            const overrides = await state.preprocessComponentStyles([...affectedStylePaths]);
            if (overrides.length > 0) {
              compiler.setResourceOverrides(overrides);
            }
          } catch (err) {
            const msg = err instanceof Error ? err.message : String(err);
            return {
              sassErrorMsg: msg,
              durationMs: performance.now() - resourceRebuildStart,
            };
          }
        }

        invalidateCompilerBatchCache(compiler);
        const rebuildResult = compiler.rebuild(rebuildTargets);
        for (const target of rebuildTargets) {
          state.recordSnapshot(target);
        }
        state.recordSnapshot(matchedResourceFile);
        state.recordSnapshot(cleanFile);

        const allOwners = new Set(directOwners);
        for (const target of rebuildTargets) {
          for (const owner of compiler.getAffectedComponentsForResource(target)) {
            allOwners.add(owner);
          }
        }
        const ownerList = [...allOwners];
        const canSendLiveHmr =
          state.enableHmr &&
          rebuildResult.exitCode === 0 &&
          ownerList.some((owner) => compiler.getHmrIdsForFile(owner).length > 0);
        const mergedResourceDiags = state.mergeWithJsSassWarnings(rebuildResult.diagnostics);
        const draftEvent = {
          kind: canSendLiveHmr ? 'component-update' : 'reload',
          file: canSendLiveHmr ? matchedResourceFile : cleanFile,
          durationMs: performance.now() - resourceRebuildStart,
          hasErrors: rebuildResult.exitCode !== 0,
          diagnostics: mergedResourceDiags,
          isStylesheetResource: isStylesheetFile,
          alsoUpdatedGlobalStyles: passthroughCssMods.length > 0,
        };
        const prepared = await options.prepareDevServerUpdate?.(draftEvent);
        draftEvent.durationMs = performance.now() - resourceRebuildStart;
        return { rebuildResult, ownerList, draftEvent, prepared };
      },
    );

    if (resourceOutcome.sassErrorMsg) {
      const msg = resourceOutcome.sassErrorMsg;
      if (!options.suppressViteDiagnosticsLog) {
        state.resolvedConfig?.logger?.error(msg);
      }
      state.hadDevServerErrorOverlay = true;
      ctx.server.ws.send({
        type: 'error',
        err: { message: msg, stack: '', id: cleanFile, plugin: 'angular-sass' },
      });
      await options.onDevServerUpdate?.({
        kind: 'error',
        file: cleanFile,
        durationMs: resourceOutcome.durationMs,
        hasErrors: true,
        message: msg,
      });
      if (supportsEnvironmentHotUpdate && isHtmlTemplateFile) {
        state.pendingHandledComponentHtmlCount++;
      }
      return [];
    }

    const { rebuildResult, ownerList, draftEvent, prepared } = resourceOutcome;
    state.surfaceDiagnostics(rebuildResult.diagnostics, null, ctx.server);
    const invalidatedOwnerMods = invalidateOwnerModules(ctx.server, ownerList);

    if (state.enableHmr && rebuildResult.exitCode === 0) {
      let sentLiveHmr = false;
      const timestamp = Date.now();
      for (const owner of ownerList) {
        const hmrIds = compiler.getHmrIdsForFile(owner);
        for (const hmrId of hmrIds) {
          const updateCode = compiler.getHmrUpdateModule(hmrId);
          if (updateCode) {
            state.activeHmrUpdates.set(hmrId, updateCode);
            ctx.server.ws.send({
              type: 'custom',
              event: 'angular:component-update',
              data: { id: hmrId, timestamp },
            });
            sentLiveHmr = true;
          }
        }
      }
      if (sentLiveHmr) {
        await options.onDevServerUpdate?.(draftEvent, prepared);
        if (supportsEnvironmentHotUpdate && isHtmlTemplateFile && passthroughCssMods.length === 0) {
          state.pendingHandledComponentHtmlCount++;
        }
        return passthroughCssMods;
      }
    }

    const resourceHasErrors = rebuildResult.exitCode !== 0;
    draftEvent.kind = 'reload';
    draftEvent.file = cleanFile;
    draftEvent.hasErrors = resourceHasErrors;
    await options.onDevServerUpdate?.(draftEvent, prepared);

    if (resourceHasErrors) {
      if (supportsEnvironmentHotUpdate && isHtmlTemplateFile) {
        state.pendingHandledComponentHtmlCount++;
      }
      return [];
    }

    if (options.devServerControlsReload) {
      if (supportsEnvironmentHotUpdate && isHtmlTemplateFile && passthroughCssMods.length === 0) {
        state.pendingHandledComponentHtmlCount++;
      }
      return passthroughCssMods;
    }

    if (invalidatedOwnerMods.length > 0) {
      return [...invalidatedOwnerMods, ...passthroughCssMods];
    }
    ctx.server.ws.send({ type: 'full-reload', path: '*' });
    if (supportsEnvironmentHotUpdate && isHtmlTemplateFile) {
      state.pendingHandledComponentHtmlCount++;
    }
    return [];
  }

  // 2. .ts / fileReplacements / tsconfig.json changes
  const matchedTsFile =
    candidates.find((c) => compiler.getEmittedModule?.(c) || compiler.getEmittedJs?.(c)) ||
    cleanFile;
  const normSnapshotTarget = toPosixPath(
    path.resolve(state.workspaceRoot, isTsconfigChange ? cleanFile : matchedTsFile),
  );
  if (state.isUnchangedOrStaleStartupFile(normSnapshotTarget)) {
    return [];
  }

  const { currentDiags, tsEvent, prepared, canSendInlineHmr } = await runWithDevServerRebuild(
    options,
    { file: matchedTsFile, kind: isTsconfigChange ? 'tsconfig' : 'ts' },
    async () => {
      if (isTsconfigChange) {
        state.refreshTsconfigMappings(state.tsconfigPath);
      }
      const prevJs =
        !isTsconfigChange && state.enableHmr
          ? (compiler.getEmittedJs?.(matchedTsFile) ??
            compiler.getEmittedModule?.(matchedTsFile)?.code ??
            '')
          : '';
      const prevIds =
        !isTsconfigChange && state.enableHmr ? compiler.getHmrIdsForFile(matchedTsFile) || [] : [];

      const tsRebuildStart = performance.now();
      invalidateCompilerBatchCache(compiler);
      compiler.rebuild([matchedTsFile]);
      state.recordSnapshot(matchedTsFile);
      state.recordSnapshot(cleanFile);

      const hasJsCustomSass = Boolean(
        options.stylePreprocessorOptions?.sass?.functions !== undefined ||
          options.stylePreprocessorOptions?.sass?.importers !== undefined,
      );
      const postResources = compiler.getAllResources();
      const uncompiledScss = postResources.filter((r) => {
        if (!SASS_FILE_RE.test(r)) return false;
        const absR = path.resolve(state.workspaceRoot, r);
        const norm = toPosixPath(absR);
        if (state.compiledComponentStyleSet.has(norm)) return false;
        if (!hasJsCustomSass && compiler.getCompiledStyleCss?.(absR) != null) {
          state.compiledComponentStyleSet.add(norm);
          return false;
        }
        return true;
      });
      if (uncompiledScss.length > 0) {
        const extraOverrides = await state.preprocessComponentStyles(uncompiledScss);
        if (extraOverrides.length > 0) {
          compiler.setResourceOverrides(extraOverrides);
          invalidateCompilerBatchCache(compiler);
          compiler.rebuild(extraOverrides.map((o) => o.path));
        }
      }

      const diags = compiler.getDiagnostics();
      const mergedTsDiags = state.mergeWithJsSassWarnings(diags);
      const hasErrors = mergedTsDiags.some((d) => d.category === 'error');
      const nextJs =
        !isTsconfigChange && state.enableHmr && !hasErrors
          ? (compiler.getEmittedJs?.(matchedTsFile) ??
            compiler.getEmittedModule?.(matchedTsFile)?.code ??
            '')
          : '';
      const nextIds =
        !isTsconfigChange && state.enableHmr && !hasErrors
          ? compiler.getHmrIdsForFile(matchedTsFile) || []
          : [];
      const inlineHmrOk =
        !isTsconfigChange &&
        state.enableHmr &&
        !hasErrors &&
        isInlineComponentHmrCompatible(prevJs, nextJs, prevIds, nextIds);

      const ev = {
        kind: inlineHmrOk ? 'component-update' : 'reload',
        file: matchedTsFile,
        durationMs: performance.now() - tsRebuildStart,
        hasErrors,
        diagnostics: mergedTsDiags,
      };
      const prep = await options.prepareDevServerUpdate?.(ev);
      ev.durationMs = performance.now() - tsRebuildStart;
      return {
        currentDiags: diags,
        tsEvent: ev,
        prepared: prep,
        canSendInlineHmr: inlineHmrOk,
      };
    },
  );

  state.surfaceDiagnostics(currentDiags, null, ctx.server);

  const changedTsPaths = [matchedTsFile];
  for (const rep of state.normalizedReplacements) {
    if (candidates.some((c) => toPosixPath(rep.with) === toPosixPath(c))) {
      changedTsPaths.push(rep.replace);
    }
  }
  const timestamp = Date.now();
  let sentInlineLiveHmr = false;
  for (const tsPath of changedTsPaths) {
    for (const hmrId of compiler.getHmrIdsForFile(tsPath)) {
      const updateCode = compiler.getHmrUpdateModule(hmrId);
      if (updateCode) {
        state.activeHmrUpdates.set(hmrId, updateCode);
        if (canSendInlineHmr) {
          ctx.server.ws.send({
            type: 'custom',
            event: 'angular:component-update',
            data: { id: hmrId, timestamp },
          });
          sentInlineLiveHmr = true;
        }
      }
    }
  }

  const invalidated = invalidateOwnerModules(ctx.server, changedTsPaths);
  if (canSendInlineHmr && sentInlineLiveHmr) {
    await options.onDevServerUpdate?.(tsEvent, prepared);
    return [];
  }
  tsEvent.kind = 'reload';
  state.activeHmrUpdates.clear();
  await options.onDevServerUpdate?.(tsEvent, prepared);

  if (tsEvent.hasErrors || options.devServerControlsReload) {
    return [];
  }
  if (invalidated.length > 0) {
    return invalidated;
  }
  return ctx.modules;
}
