import { buildApplication } from '@ngrs/build';
import { toArchitectContext } from '../context-adapter.mjs';

export async function* applicationExecutor(options = {}, context = {}, extensions) {
  const { builderContext } = await toArchitectContext(
    options,
    context,
    '@ngrs/nx:application',
  );
  try {
    yield* buildApplication(options, builderContext, extensions);
  } finally {
    await builderContext.runTeardowns();
  }
}

export default applicationExecutor;
