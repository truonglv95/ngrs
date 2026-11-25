import { computed, Directive, input } from '@angular/core';

export type GlowTone = 'emerald' | 'indigo' | 'amber' | 'rose';

@Directive({
  selector: '[appBadgeGlow]',
  host: {
    '[attr.data-glow]': 'tone()',
    '[class.badge-glow-active]': 'true',
    '[style.box-shadow]': 'glowShadow()',
  },
})
export class BadgeGlowDirective {
  readonly tone = input<GlowTone>('indigo', { alias: 'appBadgeGlow' });

  readonly accentColor = computed(() => {
    switch (this.tone()) {
      case 'emerald':
        return '#10b981';
      case 'amber':
        return '#f59e0b';
      case 'rose':
        return '#f43f5e';
      default:
        return '#6366f1';
    }
  });

  readonly glowShadow = computed(() => {
    const color = this.accentColor();
    return `0 0 0 1px ${color}, 0 0 14px -3px ${color}`;
  });
}
