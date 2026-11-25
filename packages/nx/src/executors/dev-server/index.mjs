import { executeDevServerBuilder } from '@ngrs/build';
import { toArchitectContext } from '../context-adapter.mjs';

export async function* devServerExecutor(options = {}, context = {}, extensions) {
  const { builderContext } = await toArchitectContext(
    options,
    context,
    '@ngrs/nx:dev-server',
  );
  try {
    yield* executeDevServerBuilder(options, builderContext, extensions);
  } finally {
    await builderContext.runTeardowns();
  }
}

export default devServerExecutor;
