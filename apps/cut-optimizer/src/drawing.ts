import type {Layout, Placement} from './engine.ts';
import {cutMeasurements} from './cutMeasurements.ts';

export function locatePart(layouts: Layout[], id: string, current: Placement | null) {
  for (const layout of layouts) {
    if (current?.part.id === id && layout.placements.includes(current)) {
      return {layout, placement: current};
    }
  }
  for (const layout of layouts) {
    const placement = layout.placements.find(p => p.part.id === id);
    if (placement) return {layout, placement};
  }
}

// Label a bounded number of divisions, including both ends in display units.
export function divisions(length: number, pixels: number, spacing: number) {
  const count = Math.min(12, Math.max(1, Math.floor(pixels / spacing)));
  return Array.from({length: count + 1}, (_, i) => length * i / count);
}

export function sequence(layout: Layout, trim: number, linear: boolean) {
  const offsets = cutMeasurements(layout, trim, linear);
  return layout.cuts.map((cut, i) => ({
    ...cut, number: i + 1, offset: offsets[i].distance,
    direction: cut.axis === 'x' ? 'Vertical' : 'Horizontal',
  }));
}
