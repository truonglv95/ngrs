import { Pipe, PipeTransform } from '@angular/core';

export type PipelineStatus =
  | 'healthy'
  | 'building'
  | 'warning'
  | 'todo'
  | 'in-progress'
  | 'done';

@Pipe({
  name: 'statusLabel',
})
export class StatusLabelPipe implements PipeTransform {
  transform(status: PipelineStatus | string, uppercase = false): string {
    let label: string;
    switch (status) {
      case 'healthy':
        label = 'Healthy • Ready';
        break;
      case 'building':
        label = 'Building • Active';
        break;
      case 'warning':
        label = 'Warning • Review';
        break;
      case 'done':
        label = 'Completed';
        break;
      case 'in-progress':
        label = 'In Progress';
        break;
      case 'todo':
        label = 'Queued';
        break;
      default:
        label = String(status);
        break;
    }
    return uppercase ? label.toUpperCase() : label;
  }
}
