import { TestBed } from '@angular/core/testing';
import { ProjectMetricsService } from '../../services/project-metrics.service';
import { MetricCardComponent } from './metric-card.component';

describe('MetricCardComponent & ProjectMetricsService', () => {
  it('computes aggregate pipeline metrics from signals', () => {
    const service = TestBed.inject(ProjectMetricsService);
    expect(service.targets().length).toBe(4);
    expect(service.totalPipelineMs()).toBe(166);
    expect(service.healthyTargetCount()).toBe(2);
  });

  it('renders signal inputs, @if hint block, and emits inspect output on click', () => {
    const fixture = TestBed.createComponent(MetricCardComponent);
    fixture.componentRef.setInput('metricId', 'ngrs-aot');
    fixture.componentRef.setInput('label', 'AOT Speed');
    fixture.componentRef.setInput('value', '42 ms');
    fixture.componentRef.setInput('hint', '8-core Rust Rayon');
    fixture.detectChanges();

    const emitted: string[] = [];
    fixture.componentInstance.inspect.subscribe((id) => emitted.push(id));

    const el: HTMLElement = fixture.nativeElement;
    expect(el.querySelector('.metric-label')?.textContent).toBe('AOT Speed');
    expect(el.querySelector('.metric-value')?.textContent).toBe('42 ms');
    expect(el.querySelector('.metric-hint')?.textContent).toContain('8-core Rust Rayon');

    el.querySelector<HTMLElement>('.metric-card')?.click();
    expect(emitted).toEqual(['ngrs-aot']);
  });
});
