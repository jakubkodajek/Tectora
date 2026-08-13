// @vitest-environment jsdom
/* A project of several buildings.
 *
 * The two things worth guarding: the totals are a sum over the buildings that
 * computed (a broken one must not silently drag the whole project down), and
 * one roof standing over another is counted once, not twice.
 */

import { act, renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { EMPTY_BUILDING, type BuildingData } from '@tectora/core';
import { useHistory } from '@/lib/use-history';
import {
  ONE_BUILDING,
  toCanvasState,
  useBuildings,
  type BuildingsState,
} from '@/lib/use-buildings';

const house = (over: Partial<BuildingData> = {}): BuildingData => ({
  ...EMPTY_BUILDING,
  points: [
    [0, 0],
    [12, 0],
    [12, 8],
    [0, 8],
  ],
  edgeTypes: ['eave', 'eave', 'eave', 'eave'],
  pitchDeg: 35,
  ...over,
});

/** Drives the hook the way the editor does: history outside, buildings inside. */
function setup(initial: BuildingsState = ONE_BUILDING) {
  return renderHook(() => {
    const history = useHistory<BuildingsState>(initial);
    return { history, ...useBuildings(history) };
  });
}

describe('a fresh project', () => {
  it('holds one empty building', () => {
    const { result } = setup();
    expect(result.current.buildings).toHaveLength(1);
    expect(result.current.active).toBe(0);
    expect(result.current.totals.each[0].ok).toBe(null);
  });
});

describe('adding and removing', () => {
  it('a new building becomes the active one', () => {
    const { result } = setup();
    act(() => result.current.add());
    expect(result.current.buildings).toHaveLength(2);
    expect(result.current.active, 'the new one is selected').toBe(1);
  });

  it('removing keeps the selection inside the list', () => {
    const { result } = setup();
    act(() => result.current.add());
    act(() => result.current.add());
    expect(result.current.active).toBe(2);

    act(() => result.current.remove(2));
    expect(result.current.buildings).toHaveLength(2);
    expect(result.current.active, 'never points past the end').toBe(1);
  });

  it('removing the last one leaves an empty building, not nothing', () => {
    const { result } = setup({ buildings: [house()], active: 0 });
    act(() => result.current.remove(0));
    expect(result.current.buildings, 'there is always something to draw on').toHaveLength(1);
    expect(result.current.buildings[0].points).toHaveLength(0);
  });

  it('renames without touching the geometry', () => {
    const { result } = setup({ buildings: [house()], active: 0 });
    act(() => result.current.rename(0, 'Garáž'));
    expect(result.current.buildings[0].name).toBe('Garáž');
    expect(result.current.buildings[0].points).toHaveLength(4);
  });
});

describe('edits land on the active building only', () => {
  it('changes the selected one and leaves the rest alone', () => {
    const { result } = setup({ buildings: [house(), house()], active: 1 });
    act(() => result.current.updateActive({ pitchDeg: 20 }));

    expect(result.current.buildings[0].pitchDeg).toBe(35);
    expect(result.current.buildings[1].pitchDeg).toBe(20);
  });

  it('a transient edit does not open an undo step', () => {
    const { result } = setup({ buildings: [house()], active: 0 });
    const before = result.current.history.canUndo;
    act(() => result.current.updateActive({ pitchDeg: 30 }, false));
    expect(result.current.buildings[0].pitchDeg).toBe(30);
    expect(result.current.history.canUndo).toBe(before);
  });
});

describe('the totals', () => {
  it('are a sum over the buildings', () => {
    const one = setup({ buildings: [house()], active: 0 });
    const two = setup({ buildings: [house(), house()], active: 0 });

    const a = one.result.current.totals.roofAreaM2;
    const b = two.result.current.totals.roofAreaM2;
    // Two identical houses side by side — but they overlap exactly, so the
    // engine resolves the occlusion rather than doubling. What must hold is
    // that the second one cannot make the project smaller.
    expect(b).toBeGreaterThanOrEqual(a - 1e-9);
    expect(two.result.current.totals.each).toHaveLength(2);
  });

  it('leave out a building that does not compute, and say which', () => {
    const broken = house({
      // A self-intersecting outline: the engine refuses it.
      points: [
        [0, 0],
        [10, 10],
        [10, 0],
        [0, 10],
      ],
    });
    const { result } = setup({ buildings: [house(), broken], active: 0 });

    expect(result.current.totals.failed, 'the broken one is named').toEqual([1]);
    expect(result.current.totals.each[1].ok).toBe(false);

    // The good building still contributes.
    const alone = setup({ buildings: [house()], active: 0 });
    expect(result.current.totals.planAreaM2).toBeCloseTo(
      alone.result.current.totals.planAreaM2,
      6,
    );
  });

  it('report the area hidden under a taller roof', () => {
    // A tower standing on top of the house: its footprint is inside, its eave
    // is higher, so the area underneath must be counted once.
    const tower = house({
      points: [
        [3, 2],
        [8, 2],
        [8, 6],
        [3, 6],
      ],
      eaveHeightM: 6,
    });
    const { result } = setup({ buildings: [house(), tower], active: 0 });

    expect(result.current.totals.occludedM2).toBeGreaterThan(0);

    // The project is smaller than the naive sum of the two roofs.
    const naive = result.current.totals.each.reduce(
      (s, o) => s + (o.ok === true ? o.measures.totalAreaM2 : 0),
      0,
    );
    expect(result.current.totals.roofAreaM2).toBeLessThan(naive);
  });

  it('take the ridge height from the tallest building above ground', () => {
    const tower = house({ eaveHeightM: 6 });
    const { result } = setup({ buildings: [house(), tower], active: 0 });
    const alone = setup({ buildings: [house()], active: 0 });

    expect(result.current.totals.apexHeightM).toBeCloseTo(
      alone.result.current.totals.apexHeightM + 6,
      6,
    );
  });

  it('an empty building contributes nothing but is not an error', () => {
    const { result } = setup({
      buildings: [house(), { ...EMPTY_BUILDING }],
      active: 0,
    });
    expect(result.current.totals.failed).toEqual([]);
    expect(result.current.totals.each[1].ok).toBe(null);
  });
});

describe('drawing an outline', () => {
  /*
   * The editor keeps no canvas state of its own: it derives it from the stored
   * building and writes every change back. `closed` used to be dropped on the
   * way out and recomputed as `points.length >= 3` on the way in, so the third
   * click closed the outline and a footprint could never have four corners.
   * A roof calculator that cannot draw a rectangle.
   */
  const clickPoint = (
    r: ReturnType<typeof setup>,
    p: [number, number],
  ): void => {
    const canvas = toCanvasState(
      r.result.current.buildings[r.result.current.active],
    );
    if (canvas.closed) return;
    act(() => {
      r.result.current.updateActive({
        points: [...canvas.points, p],
        edgeTypes: [...canvas.edgeTypes, 'eave'],
        closed: false,
      });
    });
  };

  it('takes a fourth corner instead of closing after the third', () => {
    const r = setup({ buildings: [{ ...EMPTY_BUILDING }], active: 0 });

    clickPoint(r, [0, 0]);
    clickPoint(r, [12, 0]);
    clickPoint(r, [12, 8]);
    clickPoint(r, [0, 8]);

    const canvas = toCanvasState(r.result.current.buildings[0]);
    expect(canvas.points).toHaveLength(4);
    expect(canvas.closed).toBe(false);
  });

  it('an outline still being drawn is not measured as a roof', () => {
    const r = setup({ buildings: [{ ...EMPTY_BUILDING }], active: 0 });
    clickPoint(r, [0, 0]);
    clickPoint(r, [12, 0]);
    clickPoint(r, [12, 8]);

    // Three points and not yet closed: nothing to compute, and no error.
    expect(r.result.current.totals.each[0].ok).toBe(null);
    expect(r.result.current.totals.roofAreaM2).toBe(0);
  });

  it('closing it makes it a roof', () => {
    const r = setup({ buildings: [{ ...EMPTY_BUILDING }], active: 0 });
    clickPoint(r, [0, 0]);
    clickPoint(r, [12, 0]);
    clickPoint(r, [12, 8]);
    clickPoint(r, [0, 8]);
    act(() => {
      r.result.current.updateActive({ closed: true });
    });

    expect(r.result.current.totals.each[0].ok).toBe(true);
    expect(r.result.current.totals.roofAreaM2).toBeGreaterThan(96);
  });

  it('a building stored without the flag is a finished roof', () => {
    // Everything saved before the flag existed, and everything the MCP server
    // writes, has no `closed` — and all of it is complete work.
    const { closed: _drop, ...withoutFlag } = house();
    const r = setup({ buildings: [withoutFlag as BuildingData], active: 0 });

    expect(toCanvasState(r.result.current.buildings[0]).closed).toBe(true);
    expect(r.result.current.totals.each[0].ok).toBe(true);
  });
});
