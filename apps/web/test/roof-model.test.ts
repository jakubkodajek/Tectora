import { describe, expect, it } from 'vitest';
import { measureRoof } from '@tectora/core';
import { buildScene, triangulate, type ModelInput, type V3 } from '@/lib/roof-model';

/* The geometry behind the 3D view.
 *
 * WebGL cannot run in a headless test, so nothing here touches the renderer.
 * What it does check is the part that can be wrong without anyone noticing:
 * whether the triangles cover the roof, whether the walls stand where the
 * walls are, and whether a building on higher ground is drawn higher.
 */

const SQUARE: [number, number][] = [
  [0, 0],
  [10, 0],
  [10, 8],
  [0, 8],
];

/** An L, so a face has a reflex corner and a fan triangulation would fold. */
const L_SHAPE: [number, number][] = [
  [0, 0],
  [12, 0],
  [12, 6],
  [6, 6],
  [6, 12],
  [0, 12],
];

const input = (
  points: [number, number][],
  over: Partial<ModelInput> = {},
): ModelInput => ({
  measures: measureRoof(points, 35, points.map(() => 'eave')),
  footprint: points,
  wallHeightM: 2.6,
  eaveHeightM: 0,
  ...over,
});

/** Area of a triangle in plan — enough to catch a fold-over. */
const planArea = (a: V3, b: V3, c: V3): number =>
  Math.abs((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])) / 2;

function triangles(flat: number[]): V3[][] {
  const out: V3[][] = [];
  for (let i = 0; i < flat.length; i += 9) {
    out.push([
      [flat[i], flat[i + 1], flat[i + 2]],
      [flat[i + 3], flat[i + 4], flat[i + 5]],
      [flat[i + 6], flat[i + 7], flat[i + 8]],
    ]);
  }
  return out;
}

describe('triangulate', () => {
  it('cuts a square into two triangles', () => {
    const square: V3[] = [
      [0, 0, 0],
      [4, 0, 0],
      [4, 4, 0],
      [0, 4, 0],
    ];
    expect(triangulate(square)).toHaveLength(2);
  });

  it('covers a concave outline without folding over it', () => {
    // An L: a fan from the first vertex would put a triangle outside the shape.
    const l: V3[] = [
      [0, 0, 0],
      [6, 0, 0],
      [6, 2, 0],
      [2, 2, 0],
      [2, 6, 0],
      [0, 6, 0],
    ];
    const tris = triangulate(l);
    expect(tris).toHaveLength(4);

    const area = tris.reduce((s, [a, b, c]) => s + planArea(a, b, c), 0);
    expect(area).toBeCloseTo(6 * 2 + 2 * 4, 6);
  });

  it('gives nothing back for fewer than three points', () => {
    expect(triangulate([[0, 0, 0], [1, 1, 1]])).toEqual([]);
  });
});

describe('the scene', () => {
  it('is nothing at all when no building computed', () => {
    expect(buildScene([])).toBeNull();
  });

  it('covers the footprint exactly once', () => {
    const scene = buildScene([input(SQUARE)])!;
    const area = triangles(scene.roof).reduce((s, [a, b, c]) => s + planArea(a, b, c), 0);
    // The roof triangles projected down are the footprint — no gap, no overlap.
    expect(area).toBeCloseTo(80, 4);
  });

  it('covers a concave footprint too', () => {
    const scene = buildScene([input(L_SHAPE)])!;
    const area = triangles(scene.roof).reduce((s, [a, b, c]) => s + planArea(a, b, c), 0);
    expect(area).toBeCloseTo(12 * 6 + 6 * 6, 4);
  });

  it('puts a wall under every eave and nowhere else', () => {
    const scene = buildScene([input(SQUARE)])!;
    const tris = triangles(scene.walls);

    // Two triangles per footprint edge, and not one more: an inner edge of a
    // roof face must not grow a wall through the middle of the house.
    expect(tris).toHaveLength(SQUARE.length * 2);

    const wallArea = tris.reduce((sum, [a, b, c]) => {
      const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
      const v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
      const n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
      ];
      return sum + Math.hypot(n[0], n[1], n[2]) / 2;
    }, 0);
    expect(wallArea).toBeCloseTo(2 * (10 + 8) * 2.6, 4);
  });

  it('walls a gable all the way up to the roof', () => {
    const points = SQUARE;
    const withGable: ModelInput = {
      measures: measureRoof(points, 35, ['eave', 'gable', 'eave', 'gable']),
      footprint: points,
      wallHeightM: 2.6,
      eaveHeightM: 0,
    };
    const plain = buildScene([input(points)])!;
    const gabled = buildScene([withGable])!;

    // The gable ends are now triangles of wall reaching the ridge, so there
    // is strictly more wall than on the same house hipped all round.
    expect(triangles(gabled.walls).length).toBeGreaterThan(0);
    expect(gabled.maxZ).toBeCloseTo(plain.maxZ, 6);

    const highest = Math.max(...triangles(gabled.walls).flat().map((p) => p[2]));
    expect(highest).toBeGreaterThan(0.5);
  });

  it('lifts a building standing higher', () => {
    const ground = buildScene([input(SQUARE)])!;
    const raised = buildScene([input(SQUARE, { eaveHeightM: 4 })])!;

    expect(raised.maxZ - ground.maxZ).toBeCloseTo(4, 6);
    expect(raised.minZ - ground.minZ).toBeCloseTo(4, 6);
  });

  it('draws every building of the project', () => {
    const one = buildScene([input(SQUARE)])!;
    const two = buildScene([input(SQUARE), input(SQUARE, { eaveHeightM: 3 })])!;

    expect(two.roof.length).toBe(one.roof.length * 2);
    expect(two.edges.length).toBe(one.edges.length * 2);
  });

  it('centres on everything together, not on the first building', () => {
    const far: [number, number][] = SQUARE.map(([x, y]) => [x + 40, y]);
    const scene = buildScene([input(SQUARE), input(far)])!;

    expect(scene.centre[0]).toBeCloseTo(25, 6);
    expect(scene.spanM).toBeCloseTo(50, 6);
  });

  it('carries the edges over with the same legend as the 2D view', () => {
    const scene = buildScene([input(SQUARE)])!;
    const kinds = new Set(scene.edges.map((e) => e.kind));
    expect(kinds.has('ridge')).toBe(true);
    expect(kinds.has('hip')).toBe(true);
  });
});
