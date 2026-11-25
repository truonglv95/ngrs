import { Component, input, output } from '@angular/core';
import { BadgeGlowDirective, GlowTone } from '../../directives/badge-glow.directive';

@Component({
  selector: 'app-metric-card',
  imports: [BadgeGlowDirective],
  template: `
    <article class="metric-card" (click)="inspect.emit(metricId())">
      <div class="metric-header">
        <span class="metric-label">{{ label() }}</span>
        <span class="metric-badge" [appBadgeGlow]="tone()">{{ badge() }}</span>
      </div>
      <div class="metric-value">{{ value() }}</div>
      @if (hint()) {
        <p class="metric-hint">{{ hint() }}</p>
      }
    </article>
  `,
  styles: `
    @use '../../../styles/tokens' as tokens;

    :host {
      display: block;
    }

    .metric-card {
      @include tokens.glass-card(1.15rem);
      cursor: pointer;

      &:hover {
        transform: translateY(-2px);
        border-color: rgba(99, 102, 241, 0.55);
      }
    }

    .metric-header {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 0.5rem;
      margin-bottom: 0.65rem;
    }

    .metric-label {
      font-size: 0.82rem;
      color: tokens.$text-secondary;
      font-weight: 500;
    }

    .metric-badge {
      @include tokens.pill-badge;
      background: rgba(99, 102, 241, 0.14);
      color: #e2e8f0;
    }

    .metric-value {
      font-size: 1.75rem;
      font-weight: 700;
      letter-spacing: -0.02em;
      color: tokens.$text-primary;
    }

    .metric-hint {
      margin: 0.45rem 0 0;
      font-size: 0.78rem;
      color: tokens.$text-secondary;
    }
  `,
})
export class MetricCardComponent {
  readonly metricId = input.required<string>();
  readonly label = input.required<string>();
  readonly value = input.required<string>();
  readonly badge = input<string>('Live');
  readonly hint = input<string>('');
  readonly tone = input<GlowTone>('indigo');

  readonly inspect = output<string>();
}
