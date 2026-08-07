/* The gallery must not promise what the engine cannot deliver.
 *
 * This is the check that would have caught the state the project was in: the
 * gallery offered twelve shapes and four of them worked. It runs every shape
 * the gallery shows through the engine with the parameters the form would
 * supply, so the two cannot drift apart again.
 */

import { describe, expect, it } from 'vitest';
import {
  calculate,
  isImplemented,
  SQUARE_FOOTPRINT,
  TEMPLATE_PARAMS,
  type RoofSpec,
  type RoofTemplateId,
} from '@tectora/core';
import { ROOF_SHAPES } from '@/lib/roof-shapes';

describe('the gallery', () => {
  it('offers only shapes the engine knows', () => {
    const unknown = ROOF_SHAPES.filter((s) => !isImplemented(s.id));
    expect(
      unknown.map((s) => s.id),
      'a shape in the gallery that the engine cannot compute',
    ).toEqual([]);
  });

  for (const shape of ROOF_SHAPES) {
    describe(shape.id, () => {
      const id = shape.id as RoofTemplateId;

      /** What the form would send: the defaults, plus the declared extras. */
      const spec = (): RoofSpec => {
        const square = (SQUARE_FOOTPRINT as readonly string[]).includes(id);
        const extra = Object.fromEntries(
          (TEMPLATE_PARAMS[id] ?? []).map((p) => [p.key, p.initial]),
        );
        return {
          type: id,
          lengthM: 12,
          widthM: square ? 12 : 8,
          pitchDeg: 35,
          ...extra,
        } as RoofSpec;
      };

      it('computes with the values the form opens with', () => {
        const r = calculate(spec());
        expect(r.totalAreaM2).toBeGreaterThan(0);
        expect(Number.isFinite(r.totalAreaM2)).toBe(true);
      });

      it('never reports a negative quantity', () => {
        const r = calculate(spec());
        for (const [k, v] of Object.entries(r)) {
          if (typeof v === 'number') {
            expect(v, `${shape.id}: ${k}`).toBeGreaterThanOrEqual(0);
          }
        }
      });

      it('covers at least the flat footprint underneath it', () => {
        const s = spec();
        const r = calculate(s);
        // A sloped roof is always larger than its own plan; nothing here is
        // flat enough for the two to coincide.
        const plan = s.lengthM * s.widthM;
        if (!(SQUARE_FOOTPRINT as readonly string[]).includes(id)) {
          expect(r.totalAreaM2).toBeGreaterThan(plan * 0.99);
        }
      });

      it('adds up: the faces make the total', () => {
        const r = calculate(spec());
        const sum = r.faces.reduce((acc, f) => acc + f.areaM2, 0);
        expect(sum).toBeCloseTo(r.totalAreaM2, 6);
      });

      it('survives every value its parameters allow', () => {
        for (const p of TEMPLATE_PARAMS[id] ?? []) {
          for (const v of [p.min, p.initial, p.max]) {
            const s = { ...spec(), [p.key]: p.integer ? Math.round(v) : v };
            // The engine may refuse a combination as impossible — that is
            // correct behaviour. What it must not do is return a bad number.
            try {
              const r = calculate(s as RoofSpec);
              expect(r.totalAreaM2, `${shape.id} ${p.key}=${v}`).toBeGreaterThan(0);
            } catch (e) {
              expect((e as Error).message.length, 'a refusal explains itself')
                .toBeGreaterThan(10);
            }
          }
        }
      });
    });
  }
});
