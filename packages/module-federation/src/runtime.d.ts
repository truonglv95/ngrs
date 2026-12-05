export interface RemoteUpdateEvent {
  type: 'mfe-update';
  remoteName: string;
  file?: string;
  timestamp: number;
}

export interface RemoteErrorEvent {
  remoteName: string;
  entryUrl: string;
  error: Error;
}

export interface InitFederationOptions {
  fetchImpl?: typeof fetch;
  hostRemoteEntry?: string | null;
  injectImportMap?: boolean;
  strictRemotes?: boolean;
  liveReload?: boolean;
  onRemoteUpdate?: (event: RemoteUpdateEvent) => void;
  onRemoteError?: (event: RemoteErrorEvent) => void;
}

export interface LoadRemoteModuleOptions<T = any> {
  remoteName?: string;
  remoteEntry?: string;
  exposedModule: string;
  fallback?: T | ((error: unknown) => T | Promise<T>);
  fetchImpl?: typeof fetch;
}

export interface ImportMap {
  imports: Record<string, string>;
  scopes?: Record<string, Record<string, string>>;
}

export interface RemoteStatus {
  status: 'healthy' | 'offline' | 'unknown';
  entryUrl: string | null;
  error: string | null;
}

export declare function compareSemver(a: string, b: string): number;
export declare function satisfiesRange(version: string, range: string): boolean;
export declare function initFederation(
  manifestOrRemotes?: string | Record<string, string>,
  options?: InitFederationOptions,
): Promise<ImportMap>;
export declare function loadRemoteModule<T = any>(
  remoteName: string,
  exposedModule: string,
  extraOptions?: { fallback?: T | ((error: unknown) => T | Promise<T>); fetchImpl?: typeof fetch },
): Promise<T>;
export declare function loadRemoteModule<T = any>(options: LoadRemoteModuleOptions<T>): Promise<T>;
export declare function getRemoteStatus(remoteName: string): RemoteStatus;
export declare function getFederationHealth(): {
  healthy: string[];
  offline: Array<{ remoteName: string; entryUrl: string | null; error: string | null }>;
};
export declare function getFederationState(): {
  initialized: boolean;
  importMap: ImportMap;
  remotes: Map<string, { baseUrl: string; manifest: any; exposes: Map<string, string> }>;
  remoteStatuses: Map<string, RemoteStatus>;
};
export declare function resetFederationState(): void;
