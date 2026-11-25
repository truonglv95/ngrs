'use strict';

const fs = require('node:fs');
const path = require('node:path');

function getCargoCdylibFileName() {
  switch (process.platform) {
    case 'darwin':
      return 'libngrs_napi.dylib';
    case 'win32':
      return 'ngrs_napi.dll';
    default:
      return 'libngrs_napi.so';
  }
}

function findNewestExistingFile(candidates) {
  let newestPath = null;
  let newestMtime = -1;
  for (const candidate of candidates) {
    try {
      const st = fs.statSync(candidate);
      if (st.isFile() && st.mtimeMs >= newestMtime) {
        newestMtime = st.mtimeMs;
        newestPath = candidate;
      }
    } catch {
      // Ignore missing candidates
    }
  }
  return newestPath ? { path: newestPath, mtimeMs: newestMtime } : null;
}

function loadNativeAddon() {
  const platformArchNode = path.join(
    __dirname,
    `ngrs.${process.platform}-${process.arch}.node`,
  );
  if (fs.existsSync(platformArchNode)) {
    return require(platformArchNode);
  }

  const localNodePath = path.join(__dirname, 'ngrs.node');
  const cdylibName = getCargoCdylibFileName();
  const workspaceRoot = path.resolve(__dirname, '..');
  const targetDirs = [];
  if (process.env.CARGO_TARGET_DIR) {
    targetDirs.push(path.resolve(process.env.CARGO_TARGET_DIR));
  }
  targetDirs.push(path.join(workspaceRoot, 'target'));

  const dylibCandidates = [];
  for (const targetDir of targetDirs) {
    dylibCandidates.push(path.join(targetDir, 'release', cdylibName));
    dylibCandidates.push(path.join(targetDir, 'debug', cdylibName));
  }

  const newestDylib = findNewestExistingFile(dylibCandidates);
  let hasLocalNode = false;
  let localNodeMtime = -1;
  try {
    const st = fs.statSync(localNodePath);
    if (st.isFile()) {
      hasLocalNode = true;
      localNodeMtime = st.mtimeMs;
    }
  } catch {
    hasLocalNode = false;
  }

  if (newestDylib && (!hasLocalNode || newestDylib.mtimeMs > localNodeMtime)) {
    const tmpNodePath = `${localNodePath}.tmp.${process.pid}`;
    try {
      fs.copyFileSync(newestDylib.path, tmpNodePath);
      fs.renameSync(tmpNodePath, localNodePath);
      hasLocalNode = true;
    } catch {
      try {
        fs.unlinkSync(tmpNodePath);
      } catch {
        // Ignore cleanup failure
      }
    }
  }

  if (!hasLocalNode) {
    throw new Error(
      `Failed to locate native @ngrs/napi addon. Checked ${localNodePath} and [${dylibCandidates.join(', ')}]. Run "cargo build -p ngrs_napi" first.`,
    );
  }

  return require(localNodePath);
}

const nativeBinding = loadNativeAddon();

const extractI18n =
  nativeBinding.extractI18nFromTemplate || nativeBinding.extractI18NFromTemplate;
const extractI18nProject =
  nativeBinding.extractI18nForProject || nativeBinding.extractI18NForProject;

const {
  compileTemplate,
  shimStyles,
  transformAngularFiles,
  compileProjectOnDisk,
  needsLinking,
  linkFile,
  linkFileAsync,
  compileSass,
  compileSassWithDeps,
  compileSassString,
  NapiProjectCompiler,
  version,
} = nativeBinding;

module.exports = nativeBinding;
module.exports.compileTemplate = compileTemplate;
module.exports.shimStyles = shimStyles;
module.exports.transformAngularFiles = transformAngularFiles;
module.exports.compileProjectOnDisk = compileProjectOnDisk;
module.exports.extractI18nFromTemplate = extractI18n;
module.exports.extractI18nForProject = extractI18nProject;
module.exports.needsLinking = needsLinking;
module.exports.linkFile = linkFile;
module.exports.linkFileAsync = linkFileAsync;
module.exports.compileSass = compileSass;
module.exports.compileSassWithDeps = compileSassWithDeps;
module.exports.compileSassString = compileSassString;
module.exports.NapiProjectCompiler = NapiProjectCompiler;
module.exports.version = version;
