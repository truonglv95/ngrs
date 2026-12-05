export interface RemoteUpdateEvent {
  type: 'mfe-update';
  remoteName: string;
  file?: string;
  timestamp: number;
}

export interface InitFederationOptions {
  fetchImpl?: typeof fetch;
  hostRemoteEntry?: string | null;
  injectImportMap?: boolean;
  liveReload?: boolean;
  onRemoteUpdate?: (event: RemoteUpdateEvent) => void;
}

export interface LoadRemoteModuleOptions {
  remoteName?: string;
  remoteEntry?: string;
  exposedModule: string;
}

export interface ImportMap {
  imports: Record<string, string>;
  scopes?: Record<string, Record<string, string>>;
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
): Promise<T>;
export declare function loadRemoteModule<T = any>(options: LoadRemoteModuleOptions): Promise<T>;
export declare function getFederationState(): {
  initialized: boolean;
  importMap: ImportMap;
  remotes: Map<string, { baseUrl: string; manifest: any; exposes: Map<string, string> }>;
};
export declare function resetFederationState(): void;
