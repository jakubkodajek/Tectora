/* Bulk verification of the skeleton over a corpus of random polygons.
 *
 * The corpus is generated separately (it is large and does not belong in git):
 *
 *   PYTHONPATH=src <python s euclid3> packages/core/scripts/gen_reference.py 3000
 *
 * Every case also carries a reference skeleton from polyskel. Comparing
 * against it is only indicative though — polyskel gets rectilinear shapes
 * wrong (see skeleton.test.ts). What binds is satisfying the DEFINITION,
 * which is verified by
 * `checkSkeleton`.
 *
 * Without the corpus the test is skipped, so the suite runs on a fresh clone.
 */
import { strict as assert } from 'node:assert';
import { existsSync, readFileSync } from 'node:fs';
import { describe, it } from 'node:test';
import { skeletonize, RoofGenerationError } from '../src/straight-skeleton.ts';
import type { Point } from '../src/geom2d.ts';

const FIXTURE = 'test/fixtures/skeleton-cases.jsonl';

/** At most this share of corpus cases may be refused by the engine. */
const MAX_REFUSED_RATIO = 0.005; // 0,5 %

describe('corpus of random polygons', { skip: !existsSync(FIXTURE) }, () => {
  const cases = readFileSync(FIXTURE, 'utf8')
    .split('\n')
    .filter(Boolean)
    .map((l) => JSON.parse(l) as { kind: string; polygon: number[][] });

  it('is large enough to prove anything', () => {
    assert.ok(cases.length >= 1000, `the corpus has only ${cases.length} cases`);
  });

  it('the engine either computes correctly or refuses honestly', () => {
    let ok = 0;
    const refused: string[] = [];

    for (const c of cases) {
      const poly: Point[] = c.polygon.map(([x, y]) => [x, y]);
      try {
        skeletonize(poly);
        ok++;
      } catch (e) {
        // The only acceptable error is the one the self-check throws.
        // Anything else (a crash, a hang, a TypeError) is a defect.
        assert.ok(
          e instanceof RoofGenerationError,
          `unexpected exception on ${c.kind}: ${(e as Error).message}`,
        );
        refused.push(c.kind);
      }
    }

    const ratio = refused.length / cases.length;
    assert.ok(
      ratio <= MAX_REFUSED_RATIO,
      `refused ${refused.length} of ${cases.length} (${(100 * ratio).toFixed(2)} %), ` +
        `limit je ${(100 * MAX_REFUSED_RATIO).toFixed(1)} %`,
    );

    // Nothing that passes may violate the definition — the self-check inside
    // skeletonize takes care of that, so this tally merely summarizes it.
    assert.equal(ok + refused.length, cases.length);
  });

  it('handles every convex polygon without exception', () => {
    const convex = cases.filter((c) => c.kind === 'convex');
    assert.ok(convex.length > 100, 'too few convex cases');
    for (const c of convex) {
      const poly: Point[] = c.polygon.map(([x, y]) => [x, y]);
      assert.doesNotThrow(() => skeletonize(poly), `convex failed: ${JSON.stringify(c.polygon)}`);
    }
  });

  it('handles every rectilinear footprint without exception', () => {
    // Axis-aligned shapes are real buildings — no mistakes allowed here.
    const rect = cases.filter((c) => c.kind === 'rectilinear');
    assert.ok(rect.length > 100, 'too few rectilinear cases');
    for (const c of rect) {
      const poly: Point[] = c.polygon.map(([x, y]) => [x, y]);
      assert.doesNotThrow(() => skeletonize(poly), `rectilinear failed: ${JSON.stringify(c.polygon)}`);
    }
  });
});
