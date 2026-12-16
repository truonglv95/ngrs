import { Injectable } from '@angular/core';

export interface SandboxDraftState {
  files?: Record<string, string>;
  publishedId?: string | null;
  publishedUrl?: string | null;
}

@Injectable({ providedIn: 'root' })
export class SandboxCloudService {
  private openDb(): Promise<IDBDatabase | null> {
    if (typeof indexedDB === 'undefined') return Promise.resolve(null);
    return new Promise((resolve) => {
      try {
        const req = indexedDB.open('ngrs-sandbox-v1', 1);
        req.onupgradeneeded = () => {
          if (!req.result.objectStoreNames.contains('workspaces')) {
            req.result.createObjectStore('workspaces');
          }
        };
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => resolve(null);
      } catch {
        resolve(null);
      }
    });
  }

  async idbGet<T>(key: string): Promise<T | null> {
    const db = await this.openDb();
    if (!db) return null;
    return new Promise((resolve) => {
      try {
        const tx = db.transaction('workspaces', 'readonly');
        const req = tx.objectStore('workspaces').get(key);
        req.onsuccess = () => resolve((req.result as T) ?? null);
        req.onerror = () => resolve(null);
      } catch {
        resolve(null);
      }
    });
  }

  async idbSet(key: string, value: unknown): Promise<void> {
    const db = await this.openDb();
    if (!db) return;
    await new Promise<void>((resolve) => {
      try {
        const tx = db.transaction('workspaces', 'readwrite');
        tx.objectStore('workspaces').put(value, key);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      } catch {
        resolve();
      }
    });
  }

  async idbDelete(key: string): Promise<void> {
    const db = await this.openDb();
    if (!db) return;
    await new Promise<void>((resolve) => {
      try {
        const tx = db.transaction('workspaces', 'readwrite');
        tx.objectStore('workspaces').delete(key);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      } catch {
        resolve();
      }
    });
  }

  async restoreWorkspace(): Promise<{
    files?: Record<string, string>;
    cloudId?: string;
    canEditCloud?: boolean;
    publishedId?: string | null;
    publishedUrl?: string | null;
  } | null> {
    try {
      const searchParams = new URLSearchParams(window.location.search);
      const id = searchParams.get('id');
      if (id) {
        const resp = await fetch(`/api/playground/${encodeURIComponent(id)}`);
        if (resp.ok) {
          const data = await resp.json();
          if (data?.files && typeof data.files === 'object') {
            const tokens = (await this.idbGet<Record<string, string>>('tokens')) || {};
            return {
              files: data.files,
              cloudId: data.id || id,
              canEditCloud: Boolean(tokens[data.id || id]),
            };
          }
        }
      }

      const hash = window.location.hash;
      if (hash.startsWith('#vfs=')) {
        const saved = JSON.parse(decodeURIComponent(escape(atob(hash.slice(5)))));
        if (saved?.files && typeof saved.files === 'object') {
          return { files: saved.files };
        }
      }

      const draft = await this.idbGet<SandboxDraftState>('draft');
      if (draft?.files && Object.keys(draft.files).length > 0) {
        if (
          draft.publishedId &&
          draft.publishedUrl &&
          !window.location.hostname.includes('localhost') &&
          !window.location.hostname.includes('127.0.0.1')
        ) {
          draft.publishedUrl = `https://ngrs-preview.anhtruonglavm2.workers.dev/p/${draft.publishedId}`;
        }
        return draft;
      }
    } catch {}
    return null;
  }

  async saveToCloud(
    files: Record<string, string>,
    existingId: string | null,
  ): Promise<{ id?: string; status: string; updated?: boolean; fallbackShare?: boolean }> {
    const tokens = (await this.idbGet<Record<string, string>>('tokens')) || {};
    const token = existingId ? tokens[existingId] : undefined;

    if (existingId && token) {
      const resp = await fetch(`/api/playground/${existingId}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', 'x-edit-token': token },
        body: JSON.stringify({ presetId: 'sandbox-angular', files }),
      });
      if (resp.ok) {
        return { id: existingId, status: 'Updated R2', updated: true };
      }
    }

    const resp = await fetch('/api/playground', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ presetId: 'sandbox-angular', files }),
    });
    if (!resp.ok) {
      const err = await resp.json().catch(() => ({}));
      if (resp.status === 404 || resp.status === 501 || err?.code === 'R2_NOT_CONFIGURED') {
        return { fallbackShare: true, status: 'Local dev: copied #vfs URL (R2 active on Cloudflare)' };
      }
      return { status: err?.error || 'R2 save failed' };
    }

    const data = await resp.json();
    if (data?.id && data?.editToken) {
      tokens[data.id] = data.editToken;
      await this.idbSet('tokens', tokens);
      return { id: data.id, status: `Saved R2 (${data.id}) — URL copied` };
    }
    return { status: 'R2 save failed' };
  }

  async forkInCloud(
    files: Record<string, string>,
    forkedFrom: string | null,
  ): Promise<{ id?: string; status: string }> {
    const resp = await fetch('/api/playground', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ presetId: 'sandbox-angular', forkedFrom, files }),
    });
    if (!resp.ok) {
      return { status: 'Fork requires Cloudflare R2' };
    }
    const data = await resp.json();
    if (data?.id && data?.editToken) {
      const tokens = (await this.idbGet<Record<string, string>>('tokens')) || {};
      tokens[data.id] = data.editToken;
      await this.idbSet('tokens', tokens);
      return { id: data.id, status: `Forked -> ${data.id}` };
    }
    return { status: 'Fork failed' };
  }

  async publishHtml(
    html: string,
    existingId: string | null,
  ): Promise<{ id?: string; previewUrl?: string; status: string }> {
    const tokens = (await this.idbGet<Record<string, string>>('tokens')) || {};
    const token = existingId ? tokens[existingId] : undefined;
    const endpoint = existingId && token ? `/api/publish/${existingId}` : '/api/publish';
    const method = existingId && token ? 'PUT' : 'POST';
    const headers: Record<string, string> = { 'Content-Type': 'application/json' };
    if (token && method === 'PUT') headers['x-edit-token'] = token;

    const resp = await fetch(endpoint, {
      method,
      headers,
      body: JSON.stringify({ title: 'ngrs Sandbox Preview', html }),
    });
    if (!resp.ok) {
      const err = await resp.json().catch(() => ({}));
      if (resp.status === 404 || resp.status === 501 || err?.code === 'R2_NOT_CONFIGURED') {
        return { status: 'Publish requires Cloudflare R2 deployment' };
      }
      return { status: err?.error || 'Publish failed' };
    }
    const data = await resp.json();
    if (data?.id && data?.previewUrl) {
      if (data.editToken) {
        tokens[data.id] = data.editToken;
        await this.idbSet('tokens', tokens);
      }
      const isLocal =
        typeof window !== 'undefined' &&
        (window.location.hostname === 'localhost' || window.location.hostname === '127.0.0.1');
      const id = data.id;
      const previewUrl = isLocal
        ? data.previewUrl
        : `https://ngrs-preview.anhtruonglavm2.workers.dev/p/${id}`;
      return {
        id,
        previewUrl,
        status: `Published ngrs-preview.../p/${id}`,
      };
    }
    return { status: 'Publish failed' };
  }
}
