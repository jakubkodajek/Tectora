import { describe, expect, it } from 'vitest';
import { calculate, measureRoof, IMPLEMENTED_TEMPLATES, type RoofTemplateId } from '@tectora/core';
import { canEditAsFootprint, footprintFor } from '@/lib/template-footprint';

/* "Edit the shape" — and nothing is lost.
 *
 * That is a promise about numbers, not about pictures: a hip roof handed over
 * to the editor has to come back out with the same area and the same ridge,
 * to the millimetre. If it does not, the button is quietly changing the
 * quantities a roofer is about to order material from.
 */

const L = 12;
const W = 8;
const PITCH = 35;

describe('a template handed to the editor', () => {
  for (const id of ['hip', 'gable', 'pyramid'] as const) {
    describe(id, () => {
      const side = id === 'pyramid' ? Math.min(L, W) : null;
      const lengthM = side ?? L;
      const widthM = side ?? W;

      it('is offered for editing', () => {
        expect(canEditAsFootprint(id)).toBe(true);
      });

      it('measures exactly the same as the template', () => {
        const seed = footprintFor(id, lengthM, widthM)!;
        const drawn = measureRoof(seed.points, PITCH, seed.edgeTypes);
        const template = calculate({
          type: id,
          lengthM,
          widthM,
          pitchDeg: PITCH,
        });

        expect(drawn.totalAreaM2).toBeCloseTo(template.totalAreaM2, 6);
        expect(drawn.ridgeLengthM).toBeCloseTo(template.ridgeLengthM, 6);
        expect(drawn.hipLengthM).toBeCloseTo(template.hipLengthM, 6);
        expect(drawn.hipCount).toBe(template.hipCount);
        expect(drawn.apexHeightM).toBeCloseTo(template.apexHeightM, 6);
        expect(drawn.eavesPerimeterM).toBeCloseTo(template.eavesPerimeterM, 6);
        // The template reports the two verges apart; the drawn roof adds them.
        expect(drawn.rakeLengthM).toBeCloseTo(
          template.rakeLeftM + template.rakeRightM,
          6,
        );
      });
    });
  }

  it('refuses the shapes the drawn editor cannot express', () => {
    // Not a shortcoming to hide: a mansard has two pitches on one slope and
    // the general engine has no way to say that. Better no button than a
    // button that changes the roof.
    for (const id of ['mansard', 'gambrel', 'butterfly', 'sawtooth', 'flat'] as const) {
      expect(canEditAsFootprint(id), id).toBe(false);
      expect(footprintFor(id, L, W), id).toBeNull();
    }
  });

  it('never offers a shape the engine cannot compute at all', () => {
    for (const id of IMPLEMENTED_TEMPLATES) {
      if (!canEditAsFootprint(id)) continue;
      const seed = footprintFor(id, L, W)!;
      expect(() => measureRoof(seed.points, PITCH, seed.edgeTypes), id).not.toThrow();
    }
  });

  it('gives nothing back for a dimension that is not a dimension', () => {
    for (const bad of [0, -3, Number.NaN]) {
      expect(footprintFor('hip' as RoofTemplateId, bad, W)).toBeNull();
      expect(footprintFor('hip' as RoofTemplateId, L, bad)).toBeNull();
    }
  });
});
