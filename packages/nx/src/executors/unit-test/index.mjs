import { executeUnitTestBuilder } from '@ngrs/build';
import { toArchitectContext } from '../context-adapter.mjs';

export async function* unitTestExecutor(options = {}, context = {}) {
  const { builderContext } = await toArchitectContext(
    options,
    context,
    '@ngrs/nx:unit-test',
  );
  try {
    yield* executeUnitTestBuilder(options, builderContext);
  } finally {
    await builderContext.runTeardowns();
  }
}

export default unitTestExecutor;
