/* Quality gate: TypeScript must produce the same numbers as the original Python.
 *
 * Reference values generated from the desktop version:
 *   PYTHONPATH=src python3 -c "from tectora.core import RoofSpec, RoofType, calculate; ..."
 *
 * As the rest of the engine is ported (skeleton, half-hip, …), more cases
 * will land here. Only once they all pass is the gate from SPEC.md §8 met.
 */
import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { calculate, type RoofSpec, type RoofTemplateId } from '../src/index.ts';

type Reference = {
  type: RoofTemplateId;
  lengthM: number;
  widthM: number;
  pitchDeg: number;
  area: number;
  ridge: number;
  hip: number;
  eaves: number;
  rakeLeft: number;
  apex: number;
};

const REFERENCE: Reference[] = [
  {
    type: 'gable', lengthM: 12, widthM: 8, pitchDeg: 35,
    area: 117.194361, ridge: 12, hip: 0, eaves: 24, rakeLeft: 9.766197, apex: 2.80083,
  },
  {
    type: 'hip', lengthM: 12, widthM: 8, pitchDeg: 35,
    area: 117.194361, ridge: 4, hip: 25.249047, eaves: 40, rakeLeft: 0, apex: 2.80083,
  },
  {
    type: 'pyramid', lengthM: 8, widthM: 8, pitchDeg: 35,
    area: 78.129574, ridge: 0, hip: 25.249047, eaves: 32, rakeLeft: 0, apex: 2.80083,
  },
  {
    type: 'shed', lengthM: 12, widthM: 8, pitchDeg: 35,
    area: 117.194361, ridge: 0, hip: 0, eaves: 24, rakeLeft: 9.766197, apex: 5.60166,
  },
];

// NFR-4 from the specification: deviation ≤ 1 mm and ≤ 0.001 m².
const TOL_LENGTH = 1e-3;
const TOL_AREA = 1e-3;

describe('parity with the original Python', () => {
  for (const ref of REFERENCE) {
    it(`${ref.type} ${ref.lengthM}×${ref.widthM} @ ${ref.pitchDeg}°`, () => {
      const spec: RoofSpec = {
        type: ref.type,
        lengthM: ref.lengthM,
        widthM: ref.widthM,
        pitchDeg: ref.pitchDeg,
      };
      const r = calculate(spec);

      const near = (got: number, want: number, tol: number, what: string) =>
        assert.ok(
          Math.abs(got - want) <= tol,
          `${what}: Python ${want}, TypeScript ${got} (difference ${Math.abs(got - want)})`,
        );

      near(r.totalAreaM2, ref.area, TOL_AREA, 'area');
      near(r.ridgeLengthM, ref.ridge, TOL_LENGTH, 'ridge');
      near(r.hipLengthM, ref.hip, TOL_LENGTH, 'hip');
      near(r.eavesPerimeterM, ref.eaves, TOL_LENGTH, 'eave');
      near(r.rakeLeftM, ref.rakeLeft, TOL_LENGTH, 'left rake');
      near(r.apexHeightM, ref.apex, TOL_LENGTH, 'ridge height');
    });
  }
});
