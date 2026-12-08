/**
 * Formats an `@ngrs/lint` / `ngrs lint` report into SARIF 2.1.0 JSON.
 *
 * @param {{ diagnostics?: Array<{ file?: string, line?: number, column?: number, severity?: string, rule?: string, message?: string }> }} report
 * @param {string} [version]
 */
export function formatLintReportAsSarif(report, version = '0.0.0') {
  const seenRules = new Map();
  for (const d of report?.diagnostics || []) {
    if (d.rule && !seenRules.has(d.rule)) {
      seenRules.set(d.rule, {
        id: d.rule,
        shortDescription: { text: d.rule },
      });
    }
  }

  return JSON.stringify(
    {
      $schema: 'https://json.schemastore.org/sarif-2.1.0.json',
      version: '2.1.0',
      runs: [
        {
          tool: {
            driver: {
              name: '@ngrs/lint',
              version,
              informationUri: 'https://github.com/truonglv95/ngrs',
              rules: [...seenRules.values()],
            },
          },
          results: (report?.diagnostics || []).map((d) => ({
            ruleId: d.rule || 'ngrs/lint',
            level: String(d.severity).toLowerCase() === 'error' ? 'error' : 'warning',
            message: { text: d.message || '' },
            locations: [
              {
                physicalLocation: {
                  artifactLocation: {
                    uri: String(d.file || '').replace(/\\/g, '/'),
                  },
                  region: {
                    startLine: Math.max(1, Number(d.line || 1)),
                    startColumn: Math.max(1, Number(d.column || 1)),
                  },
                },
              },
            ],
          })),
        },
      ],
    },
    null,
    2,
  );
}
