import { executeNgPackagrBuild } from '@ngrs/build';
import { toArchitectContext } from '../context-adapter.mjs';

/**
 * `@ngrs/nx:package` executor — thin Nx adapter delegating directly to `@ngrs/build`'s
 * Rust-powered APF library builder (`executeNgPackagrBuild`).
 */
export async function packageExecutor(rawOptions = {}, context = {}) {
  const { builderContext, workspace, options: resolvedOptions } = await toArchitectContext(
    rawOptions,
    context,
    '@ngrs/nx:package',
  );
  builderContext._workspace = workspace;
  try {
    return await executeNgPackagrBuild(resolvedOptions, builderContext);
  } finally {
    await builderContext.runTeardowns();
  }
}

export default packageExecutor;
