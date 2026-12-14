// Round 4 UI-405: the AI review's change note of a steep wall is never laid flat inside the roof, where it lands on the ridge.
import { describe, expect, it } from "vitest";
import { wallNoteSpots } from "./planlabels";

describe("where a wall's change note may sit (UI-405)", () => {
  it("beside a steep wall: outside, or along the wall, never flat inside", () => {
    for (const deg of [90, -90, 60, -46, 89]) {
      const spots = wallNoteSpots(deg);
      expect(spots.filter(([inside, , along]) => inside && !along), `${deg}`).toEqual([]);
      expect(spots[0], `${deg}`).toEqual([false, 0.5, false]);
    }
  });
  it("beside a flat wall: flat inside comes last", () => {
    const spots = wallNoteSpots(0);
    expect(spots.slice(-3)).toEqual([[true, 0.5, false], [true, 0.3, false], [true, 0.7, false]]);
    expect(spots).toHaveLength(12);
  });
});
