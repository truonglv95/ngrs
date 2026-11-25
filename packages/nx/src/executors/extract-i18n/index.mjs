import { executeExtractI18nBuilder } from '@ngrs/build';
import { toArchitectContext } from '../context-adapter.mjs';

export async function extractI18nExecutor(options = {}, context = {}) {
  const { builderContext } = await toArchitectContext(
    options,
    context,
    '@ngrs/nx:extract-i18n',
  );
  try {
    return await executeExtractI18nBuilder(options, builderContext);
  } finally {
    await builderContext.runTeardowns();
  }
}

export default extractI18nExecutor;
