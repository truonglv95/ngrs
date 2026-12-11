import { Injectable } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class SandboxNpmService {
  private openNpmCacheDb(): Promise<IDBDatabase | null> {
    if (typeof indexedDB === 'undefined') return Promise.resolve(null);
    return new Promise((resolve) => {
      try {
        const req = indexedDB.open('ngrs-npm-cache-v1', 1);
        req.onupgradeneeded = () => {
          const db = req.result;
          if (!db.objectStoreNames.contains('packages')) {
            db.createObjectStore('packages');
          }
        };
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => resolve(null);
      } catch {
        resolve(null);
      }
    });
  }

  private async readNpmCache(key: string): Promise<{ version: string; files: Record<string, string> } | null> {
    const db = await this.openNpmCacheDb();
    if (!db) return null;
    return new Promise((resolve) => {
      try {
        const tx = db.transaction('packages', 'readonly');
        const req = tx.objectStore('packages').get(key);
        req.onsuccess = () => resolve(req.result ?? null);
        req.onerror = () => resolve(null);
      } catch {
        resolve(null);
      }
    });
  }

  private async writeNpmCache(key: string, val: { version: string; files: Record<string, string> }) {
    const db = await this.openNpmCacheDb();
    if (!db) return;
    await new Promise<void>((resolve) => {
      try {
        const tx = db.transaction('packages', 'readwrite');
        tx.objectStore('packages').put(val, key);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      } catch {
        resolve();
      }
    });
  }

  parsePackageSpec(raw: string): { name: string; version: string } {
    const clean = raw.trim();
    const atIdx = clean.lastIndexOf('@');
    if (atIdx > 0) {
      return { name: clean.slice(0, atIdx), version: clean.slice(atIdx + 1) };
    }
    return { name: clean, version: '' };
  }

  private pickPackumentVersion(allData: any, rawRange: string): any {
    const versions = allData?.versions;
    if (!versions || typeof versions !== 'object') return null;
    const cleaned = (rawRange || '').trim();
    if (cleaned && versions[cleaned]) return versions[cleaned];
    const simple = cleaned.replace(/^[\^~>=<\s]+/, '').split(/\s+/)[0];
    if (simple && versions[simple]) return versions[simple];

    const m = simple.match(/^(\d+)\.(\d+)\.(\d+)/);
    if (m) {
      const maj = Number(m[1]);
      const min = Number(m[2]);
      const isTilde = cleaned.startsWith('~');
      const candidates = Object.keys(versions)
        .filter((v) => !v.includes('-'))
        .map((v) => ({ v, parts: v.split('.').map(Number) }))
        .filter((x) => x.parts.length >= 3 && x.parts[0] === maj && (!isTilde || x.parts[1] === min))
        .sort((a, b) => b.parts[0] - a.parts[0] || b.parts[1] - a.parts[1] || b.parts[2] - a.parts[2]);
      if (candidates.length > 0) return versions[candidates[0].v];
    }
    const latestTag = allData?.['dist-tags']?.latest;
    return latestTag ? versions[latestTag] : null;
  }

  private extractPackageDeps(pkgJson: any): Record<string, string> {
    const out: Record<string, string> = {};
    const peerMeta = pkgJson?.peerDependenciesMeta ?? {};
    for (const [k, v] of Object.entries<any>(pkgJson?.peerDependencies ?? {})) {
      if (!peerMeta?.[k]?.optional && typeof v === 'string') out[k] = v;
    }
    for (const [k, v] of Object.entries<any>(pkgJson?.dependencies ?? {})) {
      if (typeof v === 'string') out[k] = v;
    }
    return out;
  }

  async fetchAndUnpackNpmPackage(
    wasmMod: any,
    name: string,
    versionRange: string,
  ): Promise<{ version: string; files: Record<string, string>; dependencies: Record<string, string>; fromCache: boolean } | null> {
    if (!wasmMod?.unpack_npm_tgz) return null;
    const rawRange = (versionRange || 'latest').trim();
    const cleanRange = rawRange.replace(/^[\^~>=<\s]+/, '').split(/\s+/)[0] || 'latest';
    const cacheKey = `${name}@${cleanRange}`;
    const cached = await this.readNpmCache(cacheKey);
    if (cached?.files && Object.keys(cached.files).length > 0) {
      let deps: Record<string, string> = {};
      try {
        const pj = JSON.parse(cached.files[`/node_modules/${name}/package.json`] || '{}');
        deps = this.extractPackageDeps(pj);
      } catch {}
      return { version: cached.version, files: cached.files, dependencies: deps, fromCache: true };
    }

    const encodedName = name.startsWith('@') ? `@${encodeURIComponent(name.slice(1))}` : encodeURIComponent(name);
    let verObj: any = null;
    const metaRes = await fetch(`https://registry.npmjs.org/${encodedName}/${encodeURIComponent(cleanRange)}`);
    if (metaRes.ok) {
      verObj = await metaRes.json();
    } else {
      const allRes = await fetch(`https://registry.npmjs.org/${encodedName}`);
      if (!allRes.ok) return null;
      const allData = await allRes.json();
      verObj = this.pickPackumentVersion(allData, rawRange);
    }
    const tarballUrl: string = verObj?.dist?.tarball || '';
    if (!tarballUrl) return null;
    const tgzResp = await fetch(tarballUrl);
    if (!tgzResp.ok) return null;
    const bytes = new Uint8Array(await tgzResp.arrayBuffer());
    const unpacked = JSON.parse(wasmMod.unpack_npm_tgz(name, bytes));
    if (!unpacked || unpacked.error || !unpacked.files) return null;
    const ver = unpacked.version || verObj?.version || cleanRange;
    await this.writeNpmCache(cacheKey, { version: ver, files: unpacked.files });
    return {
      version: ver,
      files: unpacked.files,
      dependencies: this.extractPackageDeps(verObj),
      fromCache: false,
    };
  }

  async installDependencyTree(
    wasmMod: any,
    roots: Array<{ name: string; version: string }>,
    opts: {
      forceRoots?: boolean;
      hasPackage: (pkgName: string) => boolean;
      onPackageFiles: (pkgName: string, files: Record<string, string>) => void;
      onLog?: (level: 'ok' | 'error', msg: string) => void;
    },
  ): Promise<{ installedCount: number; totalFiles: number; rootVersions: Record<string, string>; mountedBatch: Record<string, string> }> {
    const MAX_PACKAGES = 80;
    const visited = new Set<string>();
    const queue = [...roots];
    const mountedBatch: Record<string, string> = {};
    const rootSet = new Set(roots.map((r) => r.name));
    const rootVersions: Record<string, string> = {};
    let installedCount = 0;
    let totalFiles = 0;

    while (queue.length > 0 && installedCount < MAX_PACKAGES) {
      const batch: Array<{ name: string; version: string }> = [];
      while (queue.length > 0 && batch.length < 4 && installedCount + batch.length < MAX_PACKAGES) {
        const next = queue.shift()!;
        if (visited.has(next.name)) continue;
        if (opts.hasPackage(next.name) && !(opts.forceRoots && rootSet.has(next.name))) continue;
        visited.add(next.name);
        batch.push(next);
      }
      if (batch.length === 0) break;

      await Promise.all(
        batch.map(async (item) => {
          try {
            const res = await this.fetchAndUnpackNpmPackage(wasmMod, item.name, item.version);
            if (!res) {
              opts.onLog?.('error', `npm ERR! 404 Not Found: ${item.name}${item.version ? '@' + item.version : ''}`);
              return;
            }
            opts.onPackageFiles(item.name, res.files);
            Object.assign(mountedBatch, res.files);
            const fileCount = Object.keys(res.files).length;
            totalFiles += fileCount;
            installedCount++;
            if (rootSet.has(item.name)) rootVersions[item.name] = `^${res.version}`;
            opts.onLog?.('ok', `+ ${item.name}@${res.version} (${fileCount} files${res.fromCache ? ', cached' : ''})`);
            for (const [depName, depVer] of Object.entries(res.dependencies)) {
              if (!visited.has(depName) && !opts.hasPackage(depName)) {
                queue.push({ name: depName, version: depVer });
              }
            }
          } catch (err: any) {
            opts.onLog?.('error', `Failed to install ${item.name}: ${err?.message || String(err)}`);
          }
        }),
      );
    }

    return { installedCount, totalFiles, rootVersions, mountedBatch };
  }
}
