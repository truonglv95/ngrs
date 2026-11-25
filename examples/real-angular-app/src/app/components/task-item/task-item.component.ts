import { Component, input, model, output } from '@angular/core';
import { BadgeGlowDirective } from '../../directives/badge-glow.directive';
import { StatusLabelPipe } from '../../pipes/status-label.pipe';
import { WorkspaceTask } from '../../services/project-metrics.service';

@Component({
  selector: 'app-task-item',
  imports: [BadgeGlowDirective, StatusLabelPipe],
  template: `
    <div class="task-item" [class.done]="completed()">
      <label class="task-checkbox-label">
        <input
          type="checkbox"
          [checked]="completed()"
          (change)="toggleCompleted()"
        />
        <span class="task-title">{{ task().title }}</span>
      </label>

      <div class="task-meta">
        <span class="area-tag">{{ task().area }}</span>
        <span
          class="state-tag"
          [appBadgeGlow]="completed() ? 'emerald' : 'amber'"
        >
          {{ (completed() ? 'done' : 'in-progress') | statusLabel }}
        </span>
        <button
          type="button"
          class="delete-btn"
          (click)="remove.emit(task().id)"
          aria-label="Remove task"
        >
          ×
        </button>
      </div>
    </div>
  `,
  styles: `
    @use '../../../styles/tokens' as tokens;

    :host {
      display: block;
    }

    .task-item {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 0.75rem;
      padding: 0.85rem 1rem;
      border-radius: tokens.$radius-md;
      background: rgba(15, 23, 42, 0.55);
      border: 1px solid tokens.$border-subtle;

      &.done .task-title {
        text-decoration: line-through;
        color: tokens.$text-secondary;
      }
    }

    .task-checkbox-label {
      display: flex;
      align-items: center;
      gap: 0.65rem;
      cursor: pointer;
      font-weight: 500;
    }

    .task-meta {
      display: flex;
      align-items: center;
      gap: 0.6rem;
    }

    .area-tag {
      @include tokens.pill-badge;
      background: rgba(99, 102, 241, 0.16);
      color: #c7d2fe;
    }

    .state-tag {
      @include tokens.pill-badge;
      background: rgba(15, 23, 42, 0.8);
    }

    .delete-btn {
      border: 1px solid tokens.$border-subtle;
      background: transparent;
      color: tokens.$text-secondary;
      border-radius: 6px;
      width: 28px;
      height: 28px;
      cursor: pointer;

      &:hover {
        color: #ffffff;
        border-color: tokens.$accent-rose;
      }
    }
  `,
})
export class TaskItemComponent {
  readonly task = input.required<WorkspaceTask>();
  readonly completed = model.required<boolean>();
  readonly remove = output<string>();

  protected toggleCompleted(): void {
    this.completed.update((prev) => !prev);
  }
}
