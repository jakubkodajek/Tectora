/* Dormers as part of the roof, not a calculation beside it.
 *
 * The gap this closes: the dormer maths existed and was tested, but
 * `measureRoof` knew nothing about it, so a project could not actually contain
 * a dormer. What matters here is that the totals come out right — that the
 * area a dormer hides is deducted exactly once, and its valleys appear.
 */

import { strict as assert } from 'node:assert';
import { describe, it } from 'node:test';
import { measureRoof } from '../src/roof-measures.ts';
import type { Dormer } from '../src/dormer.ts';
import type { Point } from '../src/geom2d.ts';

const HOUSE: Point[] = [[0, 0], [16, 0], [16, 10], [0, 10]];
const PITCH = 40;

const dormer = (over: Partial<Dormer> = {}): Dormer => ({
  kind: 'gable',
  faceIndex: 0,
  alongM: 5,
  widthM: 3,
  depthM: 2,
  pitchDeg: 35,
  frontHeightM: 1.2,
  ...over,
});

const rad = (d: number) => (d * Math.PI) / 180;

describe('a roof without dormers is unchanged', () => {
  it('reports no dormers and the same numbers as before', () => {
    const plain = measureRoof(HOUSE, PITCH);
    const empty = measureRoof(HOUSE, PITCH, undefined, [], undefined, []);

    assert.equal(plain.dormers, undefined);
    assert.equal(empty.dormers, undefined);
    assert.ok(Math.abs(plain.totalAreaM2 - empty.totalAreaM2) < 1e-9);
  });
});

describe('a dormer changes the totals', () => {
  it('adds its own area and removes what it covered', () => {
    const plain = measureRoof(HOUSE, PITCH);
    const withOne = measureRoof(HOUSE, PITCH, undefined, [], undefined, [dormer()]);

    assert.ok(withOne.dormers, 'the breakdown is reported');
    const d = withOne.dormers!.items[0];

    // The change is exactly what the dormer added minus what it hid.
    const expected = plain.totalAreaM2 + d.roofAreaM2 - d.hostRemovedAreaM2;
    assert.ok(
      Math.abs(withOne.totalAreaM2 - expected) < 1e-6,
      `total ${withOne.totalAreaM2.toFixed(4)}, expected ${expected.toFixed(4)}`,
    );
  });

  it('a steeper dormer adds area, a shallower one takes it away', () => {
    const plain = measureRoof(HOUSE, PITCH);
    const steep = measureRoof(HOUSE, PITCH, undefined, [], undefined, [
      dormer({ pitchDeg: 65 }),
    ]);
    const shallow = measureRoof(HOUSE, PITCH, undefined, [], undefined, [
      dormer({ pitchDeg: 15 }),
    ]);

    assert.ok(steep.totalAreaM2 > plain.totalAreaM2, 'steeper adds');
    assert.ok(shallow.totalAreaM2 < plain.totalAreaM2, 'shallower removes');
  });

  it('brings valleys where it meets the host', () => {
    const plain = measureRoof(HOUSE, PITCH);
    const withOne = measureRoof(HOUSE, PITCH, undefined, [], undefined, [dormer()]);

    assert.ok(withOne.valleyLengthM > plain.valleyLengthM, 'valleys appear');
    assert.equal(
      withOne.valleyCount,
      plain.valleyCount + 2,
      'a dormer meets its host on both sides',
    );
  });

  it('a gable dormer brings ridge, a hipped one brings hips', () => {
    const gable = measureRoof(HOUSE, PITCH, undefined, [], undefined, [
      dormer({ kind: 'gable' }),
    ]);
    const hipped = measureRoof(HOUSE, PITCH, undefined, [], undefined, [
      dormer({ kind: 'hip' }),
    ]);
    const plain = measureRoof(HOUSE, PITCH);

    assert.ok(gable.ridgeLengthM > plain.ridgeLengthM, 'the gable dormer has a ridge');
    assert.equal(gable.hipCount, plain.hipCount, 'and no hips');
    assert.ok(hipped.hipCount > plain.hipCount, 'the hipped dormer has hips');
  });
});

describe('several dormers', () => {
  it('add up', () => {
    const plain = measureRoof(HOUSE, PITCH);
    // The face narrows with depth — at 2 m up it spans x from 2 to 14 — so the
    // dormers are placed where they actually fit. A dormer that hangs off its
    // face is refused, and rightly so.
    const three = measureRoof(HOUSE, PITCH, undefined, [], undefined, [
      dormer({ alongM: 3, widthM: 2 }),
      dormer({ alongM: 7, widthM: 2 }),
      dormer({ alongM: 11, widthM: 2 }),
    ]);

    assert.equal(three.dormers!.count, 3);
    const net = three.dormers!.netAreaM2;
    assert.ok(Math.abs(three.totalAreaM2 - (plain.totalAreaM2 + net)) < 1e-6);
    assert.equal(three.valleyCount, plain.valleyCount + 6);
  });

  it('the breakdown matches the individual results', () => {
    const m = measureRoof(HOUSE, PITCH, undefined, [], undefined, [
      dormer({ alongM: 2 }),
      dormer({ alongM: 9, kind: 'shed' }),
    ]);
    const t = m.dormers!;

    assert.equal(
      Math.round(1000 * t.addedAreaM2),
      Math.round(1000 * t.items.reduce((s, d) => s + d.roofAreaM2, 0)),
    );
    assert.equal(
      Math.round(1000 * t.netAreaM2),
      Math.round(1000 * (t.addedAreaM2 - t.removedAreaM2)),
    );
  });
});

describe('the dormer really sits on the face it names', () => {
  it('a dormer on the far face is placed there, not on the first one', () => {
    // Face 2 is the opposite long side; a dormer there must still compute.
    const m = measureRoof(HOUSE, PITCH, undefined, [], undefined, [
      dormer({ faceIndex: 2 }),
    ]);
    assert.equal(m.dormers!.count, 1);

    // Its footprint must lie inside the house, on the far side.
    const ys = m.dormers!.items[0].footprint.map((p) => p[1]);
    assert.ok(Math.min(...ys) > 5, 'it is on the far half of the roof');
  });

  it('refuses a face that does not exist', () => {
    assert.throws(
      () => measureRoof(HOUSE, PITCH, undefined, [], undefined, [dormer({ faceIndex: 9 })]),
      /no such face/i,
    );
  });

  it('refuses a dormer that hangs off its face', () => {
    assert.throws(
      () => measureRoof(HOUSE, PITCH, undefined, [], undefined, [dormer({ depthM: 20 })]),
      /přesahuje|beyond|outside/i,
    );
  });
});

describe('the plan area never changes', () => {
  it('a dormer does not enlarge the footprint', () => {
    const plain = measureRoof(HOUSE, PITCH);
    const withOne = measureRoof(HOUSE, PITCH, undefined, [], undefined, [dormer()]);
    // A dormer sits on the roof; it does not widen the building underneath.
    assert.ok(Math.abs(withOne.planAreaM2 - plain.planAreaM2) < 1e-9);
    assert.ok(Math.abs(withOne.planAreaM2 - 16 * 10) < 1e-6);
  });
});
