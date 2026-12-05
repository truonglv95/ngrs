export type RuleSeverity = 'off' | 'warn' | 'error';

export interface LintOptions {
  workspaceRoot?: string;
  project?: string;
  tsConfig?: string;
  fix?: boolean;
  maxWarnings?: number;
  format?: 'stylish' | 'json';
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
export declare function formatLintReport(report: LintReport, format?: 'stylish' | 'json'): string;
export declare function runLintTarget(
  options?: LintOptions,
  context?: Record<string, unknown>,
): Promise<{ success: boolean; report: LintReport }>;
