export * from './config.js';
export * from './runtime.js';
export declare function buildFederation(options?: Record<string, any>, context?: any): Promise<any>;
export declare function serveFederation(options?: Record<string, any>, context?: any): AsyncGenerator<any>;
