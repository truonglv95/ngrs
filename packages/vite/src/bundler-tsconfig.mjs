import { createRequire } from 'node:module';

const localRequire = createRequire(import.meta.url);
const {
  stripJsonc,
  prepareBundlerTsconfig: nativePrepareBundlerTsconfig,
  loadTsconfigPathMappings: nativeLoadTsconfigPathMappings,
  resolveViaTsconfigPaths: nativeResolveViaTsconfigPaths,
  discoverLocalLinkedPackages: nativeDiscoverLocalLinkedPackages,
} = localRequire('@ngrs/compiler');

export function stripJsoncForTsconfig(text) {
  return stripJsonc(String(text ?? ''));
}

export function prepareBundlerTsconfig(tsconfigFile) {
  if (!tsconfigFile) return undefined;
  return nativePrepareBundlerTsconfig(String(tsconfigFile)) ?? undefined;
}

export function loadTsconfigPathMappings(tsconfigFile) {
  if (!tsconfigFile) return [];
  return nativeLoadTsconfigPathMappings(String(tsconfigFile));
}

export function resolveViaTsconfigPaths(source, mappings) {
  if (!source || !Array.isArray(mappings) || mappings.length === 0) return null;
  return nativeResolveViaTsconfigPaths(String(source), mappings) ?? null;
}

export function discoverLocalLinkedPackages(searchDirs = []) {
  return nativeDiscoverLocalLinkedPackages(
    Array.isArray(searchDirs) ? searchDirs.filter((d) => typeof d === 'string' && d.length > 0) : [],
  );
}

export function isInsideRealDirPrefixes(posixFilePath, dirPrefixes) {
  for (let i = 0; i < dirPrefixes.length; i++) {
    const p = dirPrefixes[i];
    if (posixFilePath === p || posixFilePath.startsWith(`${p}/`)) {
      return true;
    }
  }
  return false;
}
