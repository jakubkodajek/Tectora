/* The drawing has to agree with the take-off.
 *
 * Every template ships each face twice: as a number (`areaM2`, which is what
 * material is ordered from) and as a ring of vertices (which is what gets
 * drawn). Nothing forced them to describe the same face, and four templates
 * had drifted — half-hip and dutch gable left points out of the ring, mansard
 * and gambrel had one face carrying the area of several. The numbers were
 * right and the shapes were wrong, so it was invisible: no test read the
 * vertices, and nothing renders them yet.
 *
 * It would have surfaced the day a template was shown in 3D, as a roof that
 * did not match its own quantities. This is the check that stops that.
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import {
  calculate,
  isImplemented,
  SQUARE_FOOTPRINT,
  TEMPLATE_PARAMS,
  type Face,
  type RoofSpec,
  type RoofTemplateId,
} from '../src/index.ts';

/**
 * The area a face's own vertices describe.
 *
 * The ring is in 3D, but every face is planar and its slope is known, so the
 * plan area by the shoelace formula divided by cos(slope) is the sloped area
 * — the same relationship the templates use to derive their numbers.
 */
function areaFromVertices(face: Face): number {
  const v = face.vertices;
  let twice = 0;
  for (let i = 0; i < v.length; i++) {
    const p = v[i];
    const q = v[(i + 1) % v.length];
    twice += p[0] * q[1] - q[0] * p[1];
  }
  return Math.abs(twice / 2) / Math.cos((face.slopeDeg * Math.PI) / 180);
}

/** The spec a template gets in the gallery: three numbers plus its own extras. */
const specFor = (id: RoofTemplateId, lengthM: number, widthM: number): RoofSpec => ({
  type: id,
  lengthM,
  widthM: (SQUARE_FOOTPRINT as readonly string[]).includes(id) ? lengthM : widthM,
  pitchDeg: 35,
  ...Object.fromEntries((TEMPLATE_PARAMS[id] ?? []).map((p) => [p.key, p.initial])),
});

/* Every id the parameter table knows — which is every template there is,
   because a template without an entry could not be given its extras. */
const IMPLEMENTED = Object.keys(TEMPLATE_PARAMS).filter(isImplemented);

describe('every template face', () => {
  for (const id of IMPLEMENTED) {
    describe(id, () => {
      const shapes: [string, number, number][] = [
        ['16 × 10', 16, 10],
        ['9 × 7', 9, 7],
        ['24 × 8', 24, 8],
      ];

      for (const [label, L, W] of shapes) {
        it(`draws the area it claims (${label})`, () => {
          const r = calculate(specFor(id as RoofTemplateId, L, W));
          assert.ok(r.faces.length > 0, 'a roof has faces');

          for (const f of r.faces) {
            const drawn = areaFromVertices(f);
            assert.ok(
              Math.abs(drawn - f.areaM2) < 1e-6 * Math.max(1, f.areaM2),
              `${id}/${f.id}: claims ${f.areaM2.toFixed(4)} m², draws ${drawn.toFixed(4)} m²`,
            );
          }
        });

        it(`has faces that add up to the total (${label})`, () => {
          const r = calculate(specFor(id as RoofTemplateId, L, W));
          const sum = r.faces.reduce((s, f) => s + f.areaM2, 0);
          assert.ok(
            Math.abs(sum - r.totalAreaM2) < 1e-6 * r.totalAreaM2,
            `${id}: faces sum to ${sum.toFixed(4)}, total says ${r.totalAreaM2.toFixed(4)}`,
          );
        });
      }

      it('gives every face at least three points and no repeats', () => {
        const r = calculate(specFor(id as RoofTemplateId, 16, 10));
        for (const f of r.faces) {
          assert.ok(f.vertices.length >= 3, `${f.id} has ${f.vertices.length} points`);
          const seen = new Set(f.vertices.map((p) => p.join(',')));
          assert.equal(seen.size, f.vertices.length, `${f.id} repeats a point`);
        }
      });

      it('never puts a face below the ground', () => {
        const r = calculate(specFor(id as RoofTemplateId, 16, 10));
        for (const f of r.faces) {
          for (const [, , z] of f.vertices) {
            assert.ok(z >= -1e-9, `${f.id} has a point at z=${z}`);
          }
        }
      });
    });
  }
});
