import type { PluginOption, UserConfig } from 'vite';
import type { AngularVitePluginOptions } from './index.js';

export type StorybookAngularOptions = Partial<AngularVitePluginOptions>;

export declare function storybookAngular(options?: StorybookAngularOptions): PluginOption[];
export declare function withNgrsStorybook<T extends UserConfig = UserConfig>(
  viteConfig?: T,
  options?: StorybookAngularOptions,
): T;
export default withNgrsStorybook;
