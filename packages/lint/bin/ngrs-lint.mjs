#!/usr/bin/env node
import { formatLintReport, lintAngularProject } from '../src/index.mjs';

const args = process.argv.slice(2);
const opts = {
  workspaceRoot: process.cwd(),
  project: undefined,
  fix: false,
  format: 'stylish',
  maxWarnings: undefined,
  rules: {},
};

for (let i = 0; i < args.length; i++) {
  const a = args[i];
  if (a === '--help' || a === '-h') {
    process.stdout.write(
      `Usage: ngrs-lint [options]\n\nOptions:\n  -p, --project <tsconfig>     Path to tsconfig.json\n  --fix                        Automatically fix safe lint issues\n  --format <stylish|json>      Output format (default: stylish)\n  --max-warnings <n>           Fail if warning count exceeds <n>\n  --rule <name=off|warn|error> Override rule severity\n`,
    );
    process.exit(0);
  } else if (a === '--fix') {
    opts.fix = true;
  } else if ((a === '-p' || a === '--project') && i + 1 < args.length) {
    opts.project = args[++i];
  } else if (a === '--format' && i + 1 < args.length) {
    opts.format = args[++i];
  } else if (a === '--max-warnings' && i + 1 < args.length) {
    opts.maxWarnings = Number(args[++i]);
  } else if (a === '--rule' && i + 1 < args.length) {
    const raw = args[++i];
    const eq = raw.indexOf('=');
    if (eq !== -1) {
      opts.rules[raw.slice(0, eq).trim()] = raw.slice(eq + 1).trim();
    }
  }
}

const report = lintAngularProject(opts);
process.stdout.write(`${formatLintReport(report, opts.format)}\n`);
if (report.errorCount > 0) {
  process.exit(1);
}
if (typeof opts.maxWarnings === 'number' && report.warningCount > opts.maxWarnings) {
  process.stderr.write(
    `[@ngrs/lint] Warning count (${report.warningCount}) exceeded --max-warnings (${opts.maxWarnings}).\n`,
  );
  process.exit(1);
}
