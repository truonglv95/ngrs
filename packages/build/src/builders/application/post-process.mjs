import fs from 'node:fs';
import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import path from 'node:path';
import { checkBudgets } from '../../budgets.mjs';
import { writeBundleAnalyzerReport } from '../../bundle-analyzer.mjs';
import { applyI18nLocalizeBuilds } from '../../i18n-localize.mjs';
import {
  applyAutoCspToHtml,
  inlineCriticalCssInHtml,
  inlineExternalFontsInHtml,
  transformIndexHtmlContent,
} from '../../index-html.mjs';
import { prerenderStaticRoutes } from '../../prerender.mjs';
import { augmentAppWithServiceWorker } from '../../service-worker.mjs';
import { emitAngularSsrManifests } from '../../ssr-manifest.mjs';
import { calculateEstimatedTransferSizes } from '../../stats-table.mjs';
import { rewriteAndCollectCssMediaAssets, shortContentHash } from './global-styles.mjs';
import {
  classifyBundlerOutputs,
  collectInitialModulePreloads,
  executeViteFallbackServerBuild,
} from './vite-bundler.mjs';

const localRequire = createRequire(import.meta.url);
const { extractThirdPartyLicenses } = localRequire('@ngrs/compiler');

export async function finalizeApplicationBuildArtifacts({
  appOptions,
  outputOptions,
  browserOutDir,
  hashBundles,
  hashMedia,
  buildOutput,
  prebuiltServerOut,
  shouldBuildServer,
  serverInputs,
  primaryServerStem,
  defineMap,
  prebuildGlobalStylesPromise,
  prebuildGlobalScriptsPromise,
  prebuildAssetsPromise,
  styleContexts,
  collectedComponentStyles,
  compilerErrors,
  recordDiagnostics,
  logger,
  extensions,
}) {
  const bundlerResults = Array.isArray(buildOutput) ? buildOutput : [buildOutput];
  const emittedOutputs = bundlerResults.flatMap((r) => r.output || []);
  const classifiedBrowser = classifyBundlerOutputs(emittedOutputs);

  const budgetChunks = [];
  const budgetAssets = [];
  const statsFiles = [];

  let polyfillsBundleFile = null;
  let polyfillsContent = '';
  let mainBundleFile = null;
  let mainContent = '';

  for (const entry of classifiedBrowser) {
    if (entry.kind === 'chunk') {
      budgetChunks.push({
        files: [entry.fileName],
        names: entry.name !== '-' ? [entry.name] : [],
        initial: entry.initial,
      });
      budgetAssets.push({ name: entry.fileName, size: entry.size });
      statsFiles.push({
        path: entry.fileName,
        contents: entry.contents,
        size: entry.size,
        initial: entry.initial,
        name: entry.name,
      });
      if (entry.item.name === 'polyfills' && entry.item.isEntry) {
        polyfillsBundleFile = entry.fileName;
        polyfillsContent = entry.contents;
      } else if (entry.item.name === 'main' && entry.item.isEntry) {
        mainBundleFile = entry.fileName;
        mainContent = entry.contents;
      }
    } else {
      budgetAssets.push({ name: entry.fileName, size: entry.size });
      if (/\.(?:css|m?js)$/.test(entry.fileName)) {
        statsFiles.push({
          path: entry.fileName,
          contents: entry.contents,
          size: entry.size,
          initial: entry.initial,
          name: entry.name,
        });
      }
    }
  }

  const [compiledGlobalStyles, compiledGlobalScripts, resolvedAssetFiles] = await Promise.all([
    prebuildGlobalStylesPromise,
    prebuildGlobalScriptsPromise,
    prebuildAssetsPromise,
  ]);

  await Promise.all(
    resolvedAssetFiles.map(async (asset) => {
      const destAbs = path.join(browserOutDir, asset.destination);
      await mkdir(path.dirname(destAbs), { recursive: true });
      await copyFile(asset.source, destAbs);
    }),
  );

  const injectedStylesForHtml = [];
  const emittedCssMediaMap = new Map();
  for (let i = 0; i < appOptions.globalStyles.length; i++) {
    const styleBundle = appOptions.globalStyles[i];
    let css = compiledGlobalStyles[i];
    const shouldHashStyle = hashBundles && styleBundle.initial;
    const provisionalName = shouldHashStyle
      ? `${styleBundle.name}-00000000.css`
      : `${styleBundle.name}.css`;
    const loadedDirs = [...(styleContexts[i]?.loadedFiles || [])].map((f) => path.dirname(f));
    css = await rewriteAndCollectCssMediaAssets({
      css,
      targetCssFileName: provisionalName,
      candidateDirs: [...(styleContexts[i]?.entryDirs || []), ...loadedDirs, browserOutDir],
      appOptions,
      mediaSubdir: outputOptions.media,
      hashMedia,
      emittedMediaMap: emittedCssMediaMap,
    });
    const fileName = shouldHashStyle
      ? `${styleBundle.name}-${shortContentHash(css)}.css`
      : `${styleBundle.name}.css`;
    const outStylePath = path.join(browserOutDir, fileName);
    await mkdir(path.dirname(outStylePath), { recursive: true });
    await writeFile(outStylePath, css, 'utf8');
    const size = Buffer.byteLength(css, 'utf8');
    budgetChunks.push({
      files: [fileName],
      names: [styleBundle.name],
      initial: styleBundle.initial,
    });
    budgetAssets.push({ name: fileName, size });
    statsFiles.push({
      path: fileName,
      contents: css,
      size,
      initial: styleBundle.initial,
      name: styleBundle.name,
    });
    if (styleBundle.initial) {
      injectedStylesForHtml.push({ href: fileName, content: css });
    }
  }

  for (const mediaRec of emittedCssMediaMap.values()) {
    const destAbs = path.join(browserOutDir, mediaRec.destRelPosix);
    await mkdir(path.dirname(destAbs), { recursive: true });
    await writeFile(destAbs, mediaRec.bytes);
    budgetAssets.push({ name: mediaRec.destRelPosix, size: mediaRec.size });
  }

  const injectedScriptsForHtml = [];
  for (let i = 0; i < appOptions.globalScripts.length; i++) {
    const scriptBundle = appOptions.globalScripts[i];
    const js = compiledGlobalScripts[i];
    const shouldHashScript = hashBundles && scriptBundle.initial;
    const fileName = shouldHashScript
      ? `${scriptBundle.name}-${shortContentHash(js)}.js`
      : `${scriptBundle.name}.js`;
    const outScriptPath = path.join(browserOutDir, fileName);
    await mkdir(path.dirname(outScriptPath), { recursive: true });
    await writeFile(outScriptPath, js, 'utf8');
    const size = Buffer.byteLength(js, 'utf8');
    budgetChunks.push({
      files: [fileName],
      names: [scriptBundle.name],
      initial: scriptBundle.initial,
    });
    budgetAssets.push({ name: fileName, size });
    statsFiles.push({
      path: fileName,
      contents: js,
      size,
      initial: scriptBundle.initial,
      name: scriptBundle.name,
    });
    if (scriptBundle.initial) {
      injectedScriptsForHtml.push({
        src: fileName,
        isModule: false,
        defer: true,
        content: js,
      });
    }
  }

  if (appOptions.extractLicenses) {
    const licenseInputs = [];
    for (const item of emittedOutputs) {
      if (item.type === 'chunk') {
        if (Array.isArray(item.moduleIds)) {
          licenseInputs.push(...item.moduleIds);
        } else if (item.modules && typeof item.modules === 'object') {
          licenseInputs.push(...Object.keys(item.modules));
        }
      }
    }
    for (const ctx of styleContexts) {
      for (const lf of ctx.loadedFiles) {
        licenseInputs.push(lf);
      }
    }
    const licensesText = extractThirdPartyLicenses(licenseInputs, appOptions.workspaceRoot);
    await mkdir(outputOptions.base, { recursive: true });
    await writeFile(path.join(outputOptions.base, '3rdpartylicenses.txt'), licensesText, 'utf8');
  }

  if (appOptions.indexHtmlOptions && fs.existsSync(appOptions.indexHtmlOptions.input)) {
    const rawHtml = await readFile(appOptions.indexHtmlOptions.input, 'utf8');
    const htmlScripts = [...injectedScriptsForHtml];
    if (polyfillsBundleFile) {
      htmlScripts.push({ src: polyfillsBundleFile, isModule: true, content: polyfillsContent });
    }
    if (mainBundleFile) {
      htmlScripts.push({ src: mainBundleFile, isModule: true, content: mainContent });
    }

    const modulePreloads =
      appOptions.indexHtmlOptions.preloadInitial !== false &&
      appOptions.externalDependencies.length === 0
        ? collectInitialModulePreloads(emittedOutputs)
        : [];

    let finalHtml = transformIndexHtmlContent({
      html: rawHtml,
      baseHref: appOptions.baseHref,
      deployUrl: appOptions.deployUrl,
      crossOrigin: appOptions.crossOrigin,
      sri: appOptions.subresourceIntegrity,
      modulePreloads,
      styles: injectedStylesForHtml,
      scripts: htmlScripts,
    });

    if (Boolean(appOptions.optimization?.fonts?.inline)) {
      try {
        const fontRes = await inlineExternalFontsInHtml(finalHtml, {
          cacheDir: path.join(appOptions.workspaceRoot, '.angular', 'cache', 'ngrs-fonts'),
          minify: Boolean(appOptions.optimization?.styles?.minify),
          fetchImpl: extensions?.fontFetchImpl,
        });
        finalHtml = fontRes.content;
        for (const warnMsg of fontRes.warnings) logger.warn(warnMsg);
      } catch (fontErr) {
        logger.warn(
          `Font inlining skipped: ${fontErr instanceof Error ? fontErr.message : String(fontErr)}`,
        );
      }
    }

    if (
      Boolean(appOptions.optimization?.styles?.inlineCritical) &&
      injectedStylesForHtml.length > 0
    ) {
      try {
        const stylesheets = {};
        for (const s of injectedStylesForHtml) {
          if (s?.href && typeof s.content === 'string') stylesheets[s.href] = s.content;
        }
        const inlined = await inlineCriticalCssInHtml(finalHtml, {
          outputPath: browserOutDir,
          deployUrl: appOptions.deployUrl,
          minify: Boolean(appOptions.optimization?.styles?.minify),
          autoCsp: Boolean(appOptions.security?.autoCsp),
          stylesheets,
        });
        finalHtml = inlined.content;
        for (const warnMsg of inlined.warnings) logger.warn(warnMsg);
      } catch (critErr) {
        logger.warn(
          `Critical CSS inlining skipped due to error: ${critErr instanceof Error ? critErr.message : String(critErr)}`,
        );
      }
    }

    if (appOptions.security?.autoCsp) {
      finalHtml = applyAutoCspToHtml(finalHtml, appOptions.security.autoCsp);
    }
    if (typeof extensions?.indexHtmlTransformer === 'function') {
      finalHtml = await extensions.indexHtmlTransformer(finalHtml);
    }

    const outHtmlPath = path.join(browserOutDir, appOptions.indexHtmlOptions.output);
    await mkdir(path.dirname(outHtmlPath), { recursive: true });
    await writeFile(outHtmlPath, finalHtml, 'utf8');
  }

  const serverStats = [];
  if (shouldBuildServer) {
    await mkdir(outputOptions.serverDir, { recursive: true });
    const serverBuildOut =
      prebuiltServerOut ??
      (await executeViteFallbackServerBuild({
        appOptions,
        serverOutDir: outputOptions.serverDir,
        serverInputs,
        defineMap,
        recordDiagnostics,
      }));

    const srvResults = Array.isArray(serverBuildOut) ? serverBuildOut : [serverBuildOut];
    const srvClassified = classifyBundlerOutputs(srvResults.flatMap((r) => r.output || []));
    for (const entry of srvClassified) {
      if (/\.(?:css|m?js)$/.test(entry.fileName)) {
        serverStats.push({
          initial: entry.initial,
          stats: [entry.fileName, entry.name, entry.size, '-'],
        });
      }
    }

    const bootstrapCandidate = fs.existsSync(
      path.join(outputOptions.serverDir, 'main.server.mjs'),
    )
      ? 'main.server.mjs'
      : `${primaryServerStem}.mjs`;
    const supportedLocalesMap = {};
    if (appOptions.i18n?.locales) {
      const srcLoc =
        typeof appOptions.i18n.sourceLocale === 'string'
          ? appOptions.i18n.sourceLocale
          : appOptions.i18n.sourceLocale?.code || 'en-US';
      supportedLocalesMap[srcLoc] = srcLoc;
      for (const locKey of Object.keys(appOptions.i18n.locales)) {
        supportedLocalesMap[locKey] = locKey;
      }
    } else {
      supportedLocalesMap['en-US'] = '';
    }
    await emitAngularSsrManifests({
      browserOutDir: outputOptions.browserDir,
      serverOutDir: outputOptions.serverDir,
      indexHtmlFile: appOptions.indexHtmlOptions?.output || 'index.html',
      baseHref: appOptions.baseHref || '/',
      inlineCriticalCss: Boolean(appOptions.optimization?.styles?.inlineCritical),
      bootstrapChunkFile: bootstrapCandidate,
      supportedLocales: supportedLocalesMap,
      allowedHosts: Array.isArray(appOptions.security?.allowedHosts)
        ? appOptions.security.allowedHosts
        : [],
    });

    let prerenderRoutesRecord = {};
    if (appOptions.prerender || appOptions.outputMode === 'static' || appOptions.appShell) {
      const prerenderRes = await prerenderStaticRoutes({
        serverOutDir: outputOptions.serverDir,
        browserOutDir: outputOptions.browserDir,
        prerenderOption:
          appOptions.prerender || (appOptions.outputMode === 'static' ? true : false),
        appShellOption: appOptions.appShell,
        workspaceRoot: appOptions.workspaceRoot,
        sourceRoot: appOptions.projectSourceRoot,
        indexHtmlFile: appOptions.indexHtmlOptions?.output || 'index.html',
        logger,
      });
      prerenderRoutesRecord = prerenderRes.routesRecord || {};
    }

    await mkdir(outputOptions.base, { recursive: true });
    await writeFile(
      path.join(outputOptions.base, 'prerendered-routes.json'),
      `${JSON.stringify({ routes: prerenderRoutesRecord }, null, 2)}\n`,
      'utf8',
    );
  }

  let localizedDirs = [outputOptions.browserDir];
  if (appOptions.localize && appOptions.i18n) {
    const i18nRes = await applyI18nLocalizeBuilds({
      browserOutDir: outputOptions.browserDir,
      i18nConfig: appOptions.i18n,
      localizeOption: appOptions.localize,
      workspaceRoot: appOptions.workspaceRoot,
      missingTranslation: appOptions.i18nMissingTranslation,
      duplicateTranslation: appOptions.i18nDuplicateTranslation,
      logger,
    });
    if (i18nRes.errors?.length) {
      for (const errMsg of i18nRes.errors) compilerErrors.push(errMsg);
    }
    if (i18nRes.localizedLocales.length > 0) {
      localizedDirs = i18nRes.localizedLocales.map((l) => l.outDir);
    }
  }

  if (appOptions.serviceWorker) {
    for (const targetBrowserDir of localizedDirs) {
      await augmentAppWithServiceWorker({
        workspaceRoot: appOptions.workspaceRoot,
        projectRoot: appOptions.projectRoot,
        browserOutDir: targetBrowserDir,
        serviceWorkerConfigPath:
          typeof appOptions.serviceWorker === 'string' ? appOptions.serviceWorker : undefined,
        baseHref: appOptions.baseHref || '/',
      });
    }
  }

  for (const compStyle of collectedComponentStyles) {
    budgetAssets.push({
      name: path.relative(appOptions.workspaceRoot, compStyle.file),
      size: compStyle.size,
      componentStyle: true,
    });
  }

  const budgetResults = checkBudgets(appOptions.budgets, {
    chunks: budgetChunks,
    assets: budgetAssets,
  });

  const showTransferSizes = Boolean(
    appOptions.optimization.scripts || appOptions.optimization.styles.minify,
  );
  const estimatedTransferSizes = showTransferSizes
    ? await calculateEstimatedTransferSizes(statsFiles)
    : undefined;

  const browserStats = statsFiles.map((f) => ({
    initial: f.initial,
    stats: [f.path, f.name ?? '-', f.size, estimatedTransferSizes?.get(f.path) ?? '-'],
  }));

  if (appOptions.statsJson) {
    await writeFile(
      path.join(outputOptions.base, 'stats.json'),
      JSON.stringify({ chunks: budgetChunks, assets: budgetAssets }, null, 2),
      'utf8',
    );
  }

  let analyzeReportPath = null;
  if (appOptions.analyze) {
    const rep = await writeBundleAnalyzerReport({
      projectName: appOptions.projectName,
      workspaceRoot: appOptions.workspaceRoot,
      outputBaseDir: outputOptions.base,
      reportPath: typeof appOptions.analyze === 'string' ? appOptions.analyze : undefined,
      statsFiles,
      emittedOutputs,
    });
    analyzeReportPath = rep.reportPath;
  }

  return {
    budgetChunks,
    budgetAssets,
    budgetResults,
    browserStats,
    serverStats,
    showTransferSizes,
    analyzeReportPath,
  };
}
