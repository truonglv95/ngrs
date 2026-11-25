export interface NapiDiagnostic {
  code: number;
  category: string;
  message: string;
  file?: string;
  start?: number;
  length?: number;
  line?: number;
  column?: number;
}

export interface NapiTemplateOptions {
  preserveWhitespaces?: boolean;
  encapsulation?: string;
  styles?: Array<string>;
  isStandalone?: boolean;
  compilationMode?: string;
}

export interface NapiTemplateCompileResult {
  jsCode: string;
  styles: Array<string>;
  diagnostics: Array<NapiDiagnostic>;
}

export interface NapiVirtualFile {
  path: string;
  content: string;
}

export interface NapiTransformOptions {
  compilationMode?: string;
  sourceMap?: boolean;
  strictTemplates?: boolean;
  additionalFiles?: Array<NapiVirtualFile>;
}

export interface NapiEmittedFile {
  path: string;
  js: string;
  dts?: string;
}

export interface NapiCompileResult {
  files: Array<NapiEmittedFile>;
  diagnostics: Array<NapiDiagnostic>;
  exitCode: number;
}

export interface NapiI18nResult {
  bundleContent: string;
  messageCount: number;
  diagnostics: Array<NapiDiagnostic>;
}

export interface NapiLinkerOptions {
  sourceMapping?: boolean;
  linkerJitMode?: boolean;
  unknownDeclarationVersionHandling?: string;
  optimizeForBundling?: boolean;
}

export interface NapiSassResult {
  css: string;
  loadedFiles: Array<string>;
}

export interface NapiLinkResult {
  code: string;
  sourceMap?: string;
  linked: boolean;
  diagnostics: Array<NapiDiagnostic>;
}

export interface NapiFileReplacement {
  replace: string;
  with: string;
}

export interface NapiProjectOptions {
  fileReplacements?: Array<NapiFileReplacement>;
  hmr?: boolean;
  sourceMap?: boolean;
  compilationMode?: string;
  resourceOverrides?: Array<NapiVirtualFile>;
  singleThreaded?: boolean;
  emitDts?: boolean;
  deferTypecheck?: boolean;
  supportTestBed?: boolean;
  supportJitMode?: boolean;
  inlineStyleLanguage?: string;
  styleIncludePaths?: Array<string>;
}

export interface NapiExtractI18nOptions {
  format?: string;
  locale?: string;
  outputPath?: string;
  outFile?: string;
}

export interface NapiProjectI18nResult {
  outputFiles: Array<string>;
  diagnostics: Array<NapiDiagnostic>;
  exitCode: number;
}

export interface NapiRebuildResult {
  emittedFiles: Array<NapiEmittedFile>;
  diagnostics: Array<NapiDiagnostic>;
  exitCode: number;
}

export declare class NapiProjectCompiler {
  static open(
    tsconfigPath: string,
    options?: NapiProjectOptions | null,
  ): NapiProjectCompiler;
  getEmittedJs(filePath: string): string | null;
  getAllEmittedFiles(): Array<NapiEmittedFile>;
  getDiagnostics(): Array<NapiDiagnostic>;
  getResourceDependencies(filePath: string): Array<string>;
  getOwnersForResource(resourcePath: string): Array<string>;
  getAffectedComponentsForResource(resourcePath: string): Array<string>;
  getAllResources(): Array<string>;
  setResourceOverrides(files: Array<NapiVirtualFile>): void;
  clearResourceOverrides(): void;
  getHmrUpdateModule(hmrId: string): string | null;
  getHmrIdsForFile(filePath: string): Array<string>;
  rebuild(changedFiles: Array<string>): NapiRebuildResult;
  startDeferredTypecheck(): void;
  finishDeferredTypecheck(): Array<NapiDiagnostic>;
  finishDeferredTypecheckAsync(): Promise<Array<NapiDiagnostic>>;
}

export declare function compileTemplate(
  template: string,
  componentName: string,
  selector: string,
  options?: NapiTemplateOptions | null,
): NapiTemplateCompileResult;

export declare function shimStyles(
  css: string,
  contentAttr: string,
  hostAttr: string,
): string;

export declare function transformAngularFiles(
  files: Array<NapiVirtualFile>,
  options?: NapiTransformOptions | null,
): NapiCompileResult;

export declare function compileProjectOnDisk(
  tsconfigPath: string,
): NapiCompileResult;

export declare function extractI18nFromTemplate(
  html: string,
  format?: string | null,
  locale?: string | null,
): NapiI18nResult;

export declare function extractI18nForProject(
  tsconfigPath: string,
  options?: NapiExtractI18nOptions | null,
): NapiProjectI18nResult;

export declare function needsLinking(path: string, source: string): boolean;

export declare function linkFile(
  path: string,
  source: string,
  options?: NapiLinkerOptions | null,
): NapiLinkResult;

export declare function linkFileAsync(
  path: string,
  source: string,
  options?: NapiLinkerOptions | null,
): Promise<NapiLinkResult>;

export declare function compileSass(
  filePath: string,
  loadPaths?: Array<string> | null,
  minify?: boolean | null,
): string;

export declare function compileSassWithDeps(
  filePath: string,
  loadPaths?: Array<string> | null,
  minify?: boolean | null,
): NapiSassResult;

export declare function compileSassString(
  source: string,
  loadPaths?: Array<string> | null,
  minify?: boolean | null,
  indented?: boolean | null,
): string;

export declare function version(): string;
