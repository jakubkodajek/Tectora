import { describe, expect, it } from "vitest";
import { planeZ } from "./dormers";

// The north face of a house whose east gable meets a lower wing, as the core
// gives it (f32 corners read back): it starts with corners on the join at
// x = 11. A plane from the first corners alone was float noise and put the
// roof 132 km high, so a dormer placed there got a nonsense eave (Vacková
// job, 2026-11-29). Same face as tectora-core `edit::probe` tests.
const face: [number, number, number][] = [
  [11.0, 5.249999882653356, 8.439999973401427],
  [10.99999975413084, 6.141903345804382, 7.696242882140439],
  [10.99999975413084, 11.249999748542905, 3.410000296830251],
  [-0.49999998882412905, 11.249999748542905, 3.410000296830251],
  [-0.49999998882412905, 5.249999882653356, 8.444645672217321],
];

describe("planeZ", () => {
  it("takes the plane of the whole face, not of its first corners", () => {
    const tan40 = Math.tan((40 * Math.PI) / 180);
    for (const p of [
      { x: 4, y: 10.49 },
      { x: 9.25, y: 10.49 },
      { x: 1, y: 6 },
    ]) {
      const z = planeZ(face, p);
      expect(z).not.toBeNull();
      expect(Math.abs((z as number) - (3.41 + (11.25 - p.y) * tan40))).toBeLessThan(0.01);
    }
  });

  it("gives no height on a vertical face", () => {
    expect(planeZ([[0, 0, 0], [5, 0, 0], [5, 0, 3], [0, 0, 3]], { x: 2, y: 0 })).toBeNull();
  });
});
