import { buildApplication } from '@ngrs/build';
import { toArchitectContext } from '../context-adapter.mjs';

export async function* applicationExecutor(options = {}, context = {}, extensions) {
  const { builderContext, options: resolvedOptions } = await toArchitectContext(
    options,
    context,
    '@ngrs/nx:application',
  );
  try {
    yield* buildApplication(resolvedOptions, builderContext, extensions);
  } finally {
    await builderContext.runTeardowns();
  }
}

export default applicationExecutor;
