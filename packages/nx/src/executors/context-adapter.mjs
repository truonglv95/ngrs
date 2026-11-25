import path from 'node:path';
import {
  createConsoleLogger,
  createWorkspaceBuilderContext,
  loadWorkspace,
  resolveProjectName,
} from '@ngrs/build';

/**
 * Adapts an Nx `ExecutorContext` (or Angular Architect `BuilderContext`) into an `@ngrs/build`
 * workspace + `BuilderContext`, working seamlessly whether the workspace uses `project.json` +
 * `nx.json` or `angular.json`.
 */
export async function toArchitectContext(options = {}, context = {}, builderName = '@ngrs/nx:application') {
  const workspaceRoot = path.resolve(
    context?.root || context?.workspaceRoot || options?.workspaceRoot || process.cwd(),
  );
  const verbose = Boolean(options?.verbose ?? context?.isVerbose ?? false);
  const logger = context?.logger || createConsoleLogger(verbose);

  let workspace = null;
  if (context?.projectsConfigurations?.projects) {
    workspace = {
      version: context.projectsConfigurations.version ?? 2,
      defaultProject: context.nxJsonConfiguration?.defaultProject,
      projects: structuredClone(context.projectsConfigurations.projects),
    };
  } else {
    const loaded = await loadWorkspace(workspaceRoot);
    workspace = loaded.workspace;
  }

  const requestedProject =
    context?.projectName || context?.target?.project || options?.project;
  const projectName = resolveProjectName(workspace, requestedProject);
  const targetName = context?.targetName || context?.target?.target || 'build';
  const configurationName =
    context?.configurationName || context?.target?.configuration || options?.configuration;

  const target = {
    project: projectName,
    target: targetName,
    ...(configurationName ? { configuration: configurationName } : {}),
  };

  const builderContext = createWorkspaceBuilderContext({
    workspaceRoot,
    workspace,
    target,
    builderName,
    logger,
  });

  return {
    workspaceRoot,
    workspace,
    projectName,
    target,
    logger,
    builderContext,
  };
}
