export type RuleSeverity = 'off' | 'warn' | 'error';
export type LintFormat = 'stylish' | 'stylistic' | 'json' | 'sarif';

export interface LintOptions {
  workspaceRoot?: string;
  project?: string;
  tsConfig?: string;
  lintFilePatterns?: string[];
  fix?: boolean;
  quiet?: boolean;
  silent?: boolean;
  force?: boolean;
  outputFile?: string;
  maxWarnings?: number;
  format?: LintFormat;
  rules?: Record<string, RuleSeverity>;
}

export interface LintDiagnostic {
  file: string;
  line: number;
  column: number;
  severity: string;
  rule: string;
  message: string;
  fixable?: boolean;
}

export interface LintReport {
  diagnostics: LintDiagnostic[];
  errorCount: number;
  warningCount: number;
  fixedFiles: string[];
  checkedFiles: number;
}

export declare function lintAngularProject(options?: LintOptions): LintReport;
export declare function formatLintReport(report: LintReport, format?: LintFormat): string;
export declare function runLintTarget(
  options?: LintOptions,
  context?: Record<string, unknown>,
): Promise<{ success: boolean; report: LintReport }>;
