import { Component, computed, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { environment } from '../../../environments/environment';
import { MetricCardComponent } from '../../components/metric-card/metric-card.component';
import { BadgeGlowDirective, GlowTone } from '../../directives/badge-glow.directive';
import { PipelineStatus, StatusLabelPipe } from '../../pipes/status-label.pipe';
import { ProjectMetricsService } from '../../services/project-metrics.service';

@Component({
  selector: 'app-dashboard',
  imports: [RouterLink, MetricCardComponent, BadgeGlowDirective, StatusLabelPipe],
  templateUrl: './dashboard.component.html',
  styleUrl: './dashboard.component.scss',
})
export class DashboardComponent {
  protected readonly metrics = inject(ProjectMetricsService);
  protected readonly env = environment;

  protected readonly statusFilter = signal<'all' | PipelineStatus>('all');
  protected readonly lastInspectedCard = signal<string>('pipeline-latency');

  protected readonly filteredTargets = computed(() => {
    const filter = this.statusFilter();
    const all = this.metrics.targets();
    if (filter === 'all') {
      return all;
    }
    return all.filter((item) => item.status === filter);
  });

  protected setFilter(filter: 'all' | PipelineStatus): void {
    this.statusFilter.set(filter);
  }

  protected onCardInspect(cardId: string): void {
    this.lastInspectedCard.set(cardId);
  }

  protected toneForStatus(status: PipelineStatus): GlowTone {
    switch (status) {
      case 'healthy':
        return 'emerald';
      case 'building':
        return 'indigo';
      case 'warning':
        return 'amber';
      default:
        return 'rose';
    }
  }
}
