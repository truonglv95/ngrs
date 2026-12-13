export {
  BuilderSymbol,
  BuilderVersionSymbol,
  createBuilder,
  createConsoleLogger,
  createWorkspaceBuilderContext,
} from './architect-compat.mjs';
export {
  BYTES_IN_KILOBYTE,
  calculateBytes,
  checkBudgets,
  formatSize,
} from './budgets.mjs';
export {
  ansiColors,
  calculateEstimatedTransferSizes,
  formatBuildMessage,
  generateEsbuildBuildStatsTable,
  getEntryPointName,
  resolveColorsOption,
  supportColor,
  withProgress,
} from './stats-table.mjs';
export {
  applyI18nLocalizeBuilds,
  parseTranslationFile,
  translateLocalizedCode,
} from './i18n-localize.mjs';
export {
  applyAutoCspToHtml,
  inlineCriticalCssInHtml,
  inlineExternalFontsInHtml,
  transformIndexHtmlContent,
} from './index-html.mjs';
export {
  loadProxyConfiguration,
  makeUrlRegExpFromGlob,
  normalizeProxyConfiguration,
} from './proxy.mjs';
export {
  findWorkspaceFile,
  interpolateNxTokens,
  isSubDirectory,
  loadWorkspace,
  normalizeApplicationOptions,
  normalizeAssetPatterns,
  normalizeDevServerOptions,
  normalizeGlobalEntries,
  normalizeOptimization,
  normalizeSourceMaps,
  parseTargetString,
  resolveAssets,
  resolveProjectName,
  resolveTargetOptions,
  toPosixPath,
} from './workspace.mjs';
export {
  applicationBuilder,
  buildApplication,
  executeApplicationBuild,
} from './builders/application/index.mjs';
export {
  devServerBuilder,
  executeDevServer,
  executeDevServerBuilder,
  serveApplication,
  startDevServer,
} from './builders/dev-server/index.mjs';
export {
  executeExtractI18nBuilder,
  extractI18nBuilder,
} from './builders/extract-i18n/index.mjs';
export {
  executeUnitTestBuilder,
  unitTestBuilder,
} from './builders/unit-test/index.mjs';
export {
  executeNgPackagrBuild,
  executeNgPackagrBuilder,
  ngPackagrBuilder,
} from './builders/ng-packagr/index.mjs';
export {
  BUILDER_MIGRATIONS,
  initWorkspaceWithNgrsBuild,
  migrateWorkspaceJsoncText,
  ngAdd,
} from './ng-add.mjs';
export { generateAngularArtifact } from './generate.mjs';
export { createNewAngularWorkspace } from './new-workspace.mjs';
export {
  discoverStaticRoutesFromSource,
  expandDynamicPrerenderRoutes,
  generateRedirectStaticPage,
  prerenderStaticRoutes,
  resolvePrerenderRoutes,
} from './prerender.mjs';
export {
  createVitestPackageConditionsPlugin,
  getDevServerConditions,
  getPackageConditions,
} from './resolve-conditions.mjs';
export {
  createAngularSsrManifestPlugin,
  emitAngularSsrManifests,
} from './ssr-manifest.mjs';
export {
  buildBundleAnalysisModel,
  renderBundleAnalyzerHtml,
  writeBundleAnalyzerReport,
} from './bundle-analyzer.mjs';
