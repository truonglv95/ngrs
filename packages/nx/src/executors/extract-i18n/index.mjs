import { executeExtractI18nBuilder } from '@ngrs/build';
import { toArchitectContext } from '../context-adapter.mjs';

export async function extractI18nExecutor(options = {}, context = {}) {
  const { builderContext, options: resolvedOptions } = await toArchitectContext(
    options,
    context,
    '@ngrs/nx:extract-i18n',
  );
  try {
    return await executeExtractI18nBuilder(resolvedOptions, builderContext);
  } finally {
    await builderContext.runTeardowns();
  }
}

export default extractI18nExecutor;
