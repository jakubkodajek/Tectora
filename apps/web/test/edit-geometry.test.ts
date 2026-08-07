/* The geometry edits behind typed lengths and precise entry. */

import { describe, expect, it } from 'vitest';
import {
  addRelativePoint,
  edgeLength,
  gableEdges,
  revertGables,
  setEdgeLength,
  type Outline,
} from '@/lib/edit-geometry';

const RECT: Outline = {
  points: [
    [0, 0],
    [12, 0],
    [12, 8],
    [0, 8],
  ],
  edgeTypes: ['eave', 'gable', 'eave', 'gable'],
  closed: true,
};

describe('typing an edge length', () => {
  it('moves the far end and leaves the near one alone', () => {
    const o = setEdgeLength(RECT, 0, 15);
    expect(o.points[0], 'the near end stays').toEqual([0, 0]);
    expect(o.points[1][0]).toBeCloseTo(15, 6);
    expect(o.points[1][1]).toBeCloseTo(0, 6);
    expect(edgeLength(o, 0)).toBeCloseTo(15, 6);
  });

  it('keeps the direction of a diagonal edge', () => {
    const diag: Outline = {
      points: [
        [0, 0],
        [3, 4],
        [0, 8],
      ],
      edgeTypes: ['eave', 'eave', 'eave'],
      closed: true,
    };
    // The edge is 5 long; asking for 10 doubles it along the same line.
    const o = setEdgeLength(diag, 0, 10);
    expect(o.points[1][0]).toBeCloseTo(6, 6);
    expect(o.points[1][1]).toBeCloseTo(8, 6);
  });

  it('works on the closing edge as well as the others', () => {
    const o = setEdgeLength(RECT, 3, 10);
    // Edge 3 runs from point 3 back to point 0, so point 0 is the one that moves.
    expect(o.points[3], 'the near end stays').toEqual([0, 8]);
    expect(edgeLength(o, 3)).toBeCloseTo(10, 6);
  });

  it('rounds to the millimetre — nothing finer means anything on site', () => {
    const o = setEdgeLength(RECT, 0, 12.00049);
    expect(o.points[1][0]).toBeCloseTo(12, 6);
  });

  it('refuses lengths that are not lengths', () => {
    for (const bad of [0, -3, NaN, Infinity]) {
      expect(setEdgeLength(RECT, 0, bad)).toBe(RECT);
    }
  });

  it('leaves an index outside the outline alone', () => {
    expect(setEdgeLength(RECT, 9, 5)).toBe(RECT);
    expect(setEdgeLength(RECT, -1, 5)).toBe(RECT);
  });

  it('does not touch the edge types', () => {
    expect(setEdgeLength(RECT, 0, 15).edgeTypes).toEqual(RECT.edgeTypes);
  });
});

describe('precise entry', () => {
  const empty: Outline = { points: [], edgeTypes: [], closed: false };

  it('draws a rectangle from four typed steps', () => {
    let o = addRelativePoint(empty, 'right', 12);
    o = addRelativePoint(o, 'up', 8);
    o = addRelativePoint(o, 'left', 12);

    expect(o.points).toEqual([
      [0, 0],
      [12, 0],
      [12, 8],
      [0, 8],
    ]);
    // Closing is the canvas's job; the outline is ready for it.
    expect(o.closed).toBe(false);
  });

  it('starts at the origin when nothing is drawn yet', () => {
    const o = addRelativePoint(empty, 'right', 5);
    expect(o.points).toEqual([
      [0, 0],
      [5, 0],
    ]);
    expect(o.edgeTypes).toHaveLength(2);
  });

  it('every point gets an edge type', () => {
    let o = addRelativePoint(empty, 'right', 3);
    o = addRelativePoint(o, 'up', 3);
    o = addRelativePoint(o, 'left', 3);
    expect(o.edgeTypes).toHaveLength(o.points.length);
  });

  it('adds nothing once the outline is closed', () => {
    expect(addRelativePoint(RECT, 'right', 5)).toBe(RECT);
  });

  it('refuses a step that is not a distance', () => {
    for (const bad of [0, -2, NaN]) {
      expect(addRelativePoint(empty, 'up', bad)).toBe(empty);
    }
  });
});

describe('reverting gables', () => {
  it('turns every gable back into an eave', () => {
    expect(gableEdges(RECT)).toEqual([1, 3]);
    const o = revertGables(RECT);
    expect(gableEdges(o)).toEqual([]);
    expect(o.points, 'the geometry is untouched').toEqual(RECT.points);
  });

  it('is harmless when there is nothing to revert', () => {
    const plain: Outline = { ...RECT, edgeTypes: ['eave', 'eave', 'eave', 'eave'] };
    expect(revertGables(plain).edgeTypes).toEqual(plain.edgeTypes);
  });
});
