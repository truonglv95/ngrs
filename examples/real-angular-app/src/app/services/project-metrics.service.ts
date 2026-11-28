import { computed, Injectable, signal } from '@angular/core';
import { PipelineStatus } from '../pipes/status-label.pipe';

export interface BuildTargetMetric {
  id: string;
  name: string;
  engine: string;
  durationMs: number;
  bundleKb: number;
  status: PipelineStatus;
}

export interface WorkspaceTask {
  id: string;
  title: string;
  area: 'compiler' | 'bundler' | 'hmr' | 'router';
  completed: boolean;
  priority: 'high' | 'medium' | 'low';
}

@Injectable({
  providedIn: 'root',
})
export class ProjectMetricsService {
  readonly targets = signal<BuildTargetMetric[]>([
    {
      id: 'ngrs-aot',
      name: 'Rust Ivy AOT Compiler (@ngrs/compiler)',
      engine: 'Rust + 8-Core Rayon',
      durationMs: 28,
      bundleKb: 68.4,
      status: 'healthy',
    },
    {
      id: 'rolldown-bundle',
      name: 'Vite 8 Production Bundler',
      engine: 'Rolldown + Oxc + LightningCSS',
      durationMs: 84,
      bundleKb: 142.8,
      status: 'healthy',
    },
    {
      id: 'ivy-linker',
      name: 'Angular 21 Partial Ivy Linker',
      engine: 'ngrs_ngtsc::linker + Disk Cache',
      durationMs: 14,
      bundleKb: 54.2,
      status: 'healthy',
    },
    {
      id: 'scss-pipeline',
      name: 'Component & Global SCSS Styles',
      engine: 'Single-Pass Rust grass_compiler',
      durationMs: 4,
      bundleKb: 6.5,
      status: 'healthy',
    },
  ]);

  readonly tasks = signal<WorkspaceTask[]>([
    {
      id: 'task-1',
      title: 'Compile standalone Angular 21 signal components via @ngrs/compiler',
      area: 'compiler',
      completed: true,
      priority: 'high',
    },
    {
      id: 'task-2',
      title: 'Split lazy @angular/router routes with Vite 8 Rolldown chunks',
      area: 'router',
      completed: true,
      priority: 'high',
    },
    {
      id: 'task-3',
      title: 'Stream live template HMR updates over /@ng/component',
      area: 'hmr',
      completed: false,
      priority: 'high',
    },
    {
      id: 'task-4',
      title: 'Verify production budgets and fileReplacements in Chrome V8',
      area: 'bundler',
      completed: false,
      priority: 'medium',
    },
  ]);

  readonly selectedTargetId = signal<string>('ngrs-aot');

  readonly totalPipelineMs = computed(() =>
    this.targets().reduce((sum, item) => sum + item.durationMs, 0),
  );

  readonly healthyTargetCount = computed(
    () => this.targets().filter((item) => item.status === 'healthy').length,
  );

  readonly completedTaskCount = computed(
    () => this.tasks().filter((task) => task.completed).length,
  );

  readonly remainingTaskCount = computed(
    () => this.tasks().filter((task) => !task.completed).length,
  );

  readonly completionPercent = computed(() => {
    const list = this.tasks();
    if (list.length === 0) {
      return 100;
    }
    return Math.round((this.completedTaskCount() / list.length) * 100);
  });

  readonly selectedTarget = computed(
    () => this.targets().find((item) => item.id === this.selectedTargetId()) ?? this.targets()[0],
  );

  selectTarget(id: string): void {
    this.selectedTargetId.set(id);
  }

  setTaskCompleted(taskId: string, completed: boolean): void {
    this.tasks.update((items) =>
      items.map((item) => (item.id === taskId ? { ...item, completed } : item)),
    );
  }

  addTask(title: string, area: WorkspaceTask['area']): void {
    const clean = title.trim();
    if (!clean) {
      return;
    }
    const nextId = `task-${Date.now()}`;
    this.tasks.update((items) => [
      ...items,
      {
        id: nextId,
        title: clean,
        area,
        completed: false,
        priority: 'medium',
      },
    ]);
  }

  removeTask(taskId: string): void {
    this.tasks.update((items) => items.filter((item) => item.id !== taskId));
  }
}
