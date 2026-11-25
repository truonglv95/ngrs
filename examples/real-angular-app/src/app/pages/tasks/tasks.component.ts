import { Component, computed, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { TaskItemComponent } from '../../components/task-item/task-item.component';
import { BadgeGlowDirective } from '../../directives/badge-glow.directive';
import { ProjectMetricsService, WorkspaceTask } from '../../services/project-metrics.service';

@Component({
  selector: 'app-tasks',
  imports: [FormsModule, TaskItemComponent, BadgeGlowDirective],
  templateUrl: './tasks.component.html',
  styleUrl: './tasks.component.scss',
})
export class TasksComponent {
  protected readonly metrics = inject(ProjectMetricsService);

  protected searchQuery = '';
  protected newTaskTitle = '';
  protected newTaskArea: WorkspaceTask['area'] = 'compiler';

  protected readonly querySignal = signal<string>('');
  protected readonly filterMode = signal<'all' | 'active' | 'completed'>('all');

  protected readonly visibleTasks = computed(() => {
    const query = this.querySignal().trim().toLowerCase();
    const mode = this.filterMode();

    return this.metrics.tasks().filter((task) => {
      if (mode === 'active' && task.completed) {
        return false;
      }
      if (mode === 'completed' && !task.completed) {
        return false;
      }
      if (query && !task.title.toLowerCase().includes(query) && !task.area.includes(query)) {
        return false;
      }
      return true;
    });
  });

  protected onSearchChange(value: string): void {
    this.searchQuery = value;
    this.querySignal.set(value);
  }

  protected submitNewTask(): void {
    if (!this.newTaskTitle.trim()) {
      return;
    }
    this.metrics.addTask(this.newTaskTitle, this.newTaskArea);
    this.newTaskTitle = '';
  }
}
