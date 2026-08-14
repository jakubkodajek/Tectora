/* The roof templates beyond the basic four.
 *
 * Every one of these is an exact closed-form result, not a skeleton
 * simulation — the shapes are regular enough that the geometry can be written
 * down, and a formula cannot drift the way a simulation can.
 *
 * The derivations are in the comments, because a number nobody can re-derive
 * is a number nobody can trust.
 */

import type { Face, RoofResult, RoofSpec } from './index.ts';
import { InvalidSpecError } from './index.ts';

const rad = (deg: number) => (deg * Math.PI) / 180;

/** Roof dimensions including overhangs — the roof is larger than the walls. */
function dims(spec: RoofSpec): { L: number; W: number } {
  const o = spec.eaveOverhangM ?? 0;
  let L = spec.lengthM + 2 * o;
  let W = spec.widthM + 2 * o;
  // Everything below assumes the longer side is L.
  if (L < W) [L, W] = [W, L];
  return { L, W };
}

/* ------------------------------------------------------------------ flat */

/**
 * Flat roof.
 *
 * Not truly flat — it always drains, typically at 1–5°. One plane, and unlike
 * a shed roof there is no rake: a flat roof is bounded by a parapet all round,
 * so every edge is an eave.
 */
export function calcFlat(spec: RoofSpec): RoofResult {
  const { L, W } = dims(spec);
  const a = rad(spec.pitchDeg);
  const area = (L * W) / Math.cos(a);

  return {
    totalAreaM2: area,
    ridgeLengthM: 0,
    hipLengthM: 0,
    hipCount: 0,
    valleyLengthM: 0,
    valleyCount: 0,
    rakeLeftM: 0,
    rakeRightM: 0,
    eavesPerimeterM: 2 * (L + W),
    apexHeightM: W * Math.tan(a),
    faces: [
      {
        id: 'shed_plane',
        areaM2: area,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [L, 0, 0],
          [L, W, W * Math.tan(a)],
          [0, W, W * Math.tan(a)],
        ],
      },
    ],
  };
}

/* ------------------------------------------------------------- butterfly */

/**
 * Butterfly roof — two planes falling INWARD to a central valley.
 *
 * A gable turned upside down. The water collects in the middle, so the gutter
 * runs along the valley, not along the outer edges; `eavesPerimeterM` counts
 * the two outer edges because they still need edge trim, and the valley is
 * reported separately as what it is.
 */
export function calcButterfly(spec: RoofSpec): RoofResult {
  const { L, W } = dims(spec);
  const a = rad(spec.pitchDeg);

  const slopeLen = W / 2 / Math.cos(a);
  const halfPlane = L * slopeLen;
  const rise = (W / 2) * Math.tan(a);

  return {
    totalAreaM2: 2 * halfPlane,
    ridgeLengthM: 0,
    hipLengthM: 0,
    hipCount: 0,
    // The single valley down the middle is where the whole roof drains.
    valleyLengthM: L,
    valleyCount: 1,
    rakeLeftM: W / Math.cos(a),
    rakeRightM: W / Math.cos(a),
    eavesPerimeterM: 2 * L,
    // The high point is at the outer edges, measured above the valley.
    apexHeightM: rise,
    faces: [
      {
        id: 'front_slope',
        areaM2: halfPlane,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, rise],
          [L, 0, rise],
          [L, W / 2, 0],
          [0, W / 2, 0],
        ],
      },
      {
        id: 'back_slope',
        areaM2: halfPlane,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, W, rise],
          [L, W, rise],
          [L, W / 2, 0],
          [0, W / 2, 0],
        ],
      },
    ],
  };
}

/* -------------------------------------------------------------- half hip */

/**
 * Half-hip (Krüppelwalm) — a gable whose top is cut back by a small hip.
 *
 * `halfHipDepthM` (d) is how far the hip reaches in from each end, in plan.
 * d = 0 is a plain gable, d = W/2 is a full hip.
 *
 * Derivation. The vertical gable wall rises to height h = (W/2 − d)·tan θ.
 * At that height the two side planes have converged inward by h/tan θ each,
 * so the wall is W − 2(W/2 − d) = 2d wide at the top. The hip face is the
 * triangle from that 2d-wide line to the ridge end at plan distance d, so its
 * plan area is d². The ridge loses d at each end.
 */
export function calcHalfHip(spec: RoofSpec): RoofResult {
  const { L, W } = dims(spec);
  const a = rad(spec.pitchDeg);
  const d = spec.halfHipDepthM ?? 0;

  if (!(d > 0 && d < W / 2)) {
    throw new InvalidSpecError(
      `Half-hip depth must be between 0 and ${(W / 2).toFixed(2)} m ` +
        `(half the width), got ${d} m. Use a gable roof for 0 and a hip roof ` +
        'for the full half-width.',
    );
  }
  if (L - 2 * d <= 0) {
    throw new InvalidSpecError(
      `Half-hip depth ${d} m leaves no ridge on a ${L} m long roof.`,
    );
  }

  const cos = Math.cos(a);
  const tan = Math.tan(a);
  const apexH = (W / 2) * tan;
  const gableTopH = (W / 2 - d) * tan;

  const hipPlan = d * d;
  const hipArea = hipPlan / cos;
  const sideArea = (L * W - 2 * hipPlan) / 2 / cos;

  // The hip edge runs from the ridge end to the corner of the gable top, so
  // it climbs d·tan θ over a plan diagonal of d√2.
  const hipLen = Math.hypot(d, d, d * tan);

  const rx0 = d;
  const rx1 = L - d;

  return {
    totalAreaM2: 2 * sideArea + 2 * hipArea,
    ridgeLengthM: L - 2 * d,
    hipLengthM: 4 * hipLen,
    hipCount: 4,
    valleyLengthM: 0,
    valleyCount: 0,
    // Two rake segments per end, from the eave up to the gable top corner.
    rakeLeftM: (W - 2 * d) / cos,
    rakeRightM: (W - 2 * d) / cos,
    // The long sides, plus the hip's own eave along the top of each gable wall.
    eavesPerimeterM: 2 * L + 4 * d,
    apexHeightM: apexH,
    faces: [
      /*
       * Six points, not four. Each long slope runs eave, up the end wall to
       * the corner of the gable top, along the hip to the ridge, back along
       * the ridge, down the other hip, and home. Leaving the two gable-top
       * corners out drew a shape 7 % smaller than the `areaM2` beside it —
       * invisible until something renders these, and then the roof on screen
       * would not be the roof in the take-off.
       */
      {
        id: 'front_slope',
        areaM2: sideArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [L, 0, 0],
          [L, W / 2 - d, gableTopH],
          [rx1, W / 2, apexH],
          [rx0, W / 2, apexH],
          [0, W / 2 - d, gableTopH],
        ],
      },
      {
        id: 'back_slope',
        areaM2: sideArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, W, 0],
          [L, W, 0],
          [L, W / 2 + d, gableTopH],
          [rx1, W / 2, apexH],
          [rx0, W / 2, apexH],
          [0, W / 2 + d, gableTopH],
        ],
      },
      {
        id: 'left_hip',
        areaM2: hipArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, W / 2 - d, gableTopH],
          [0, W / 2 + d, gableTopH],
          [rx0, W / 2, apexH],
        ],
      },
      {
        id: 'right_hip',
        areaM2: hipArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [L, W / 2 - d, gableTopH],
          [L, W / 2 + d, gableTopH],
          [rx1, W / 2, apexH],
        ],
      },
    ],
  };
}

/* ----------------------------------------------------------- dutch gable */

/**
 * Dutch gable — a hip roof with a small vertical gable at each ridge end.
 *
 * The opposite of a half-hip: hipped at the bottom, gabled at the top.
 * `dutchGableDepthM` (dd) is the plan depth the hip reaches before the gable
 * wall takes over.
 *
 * The hip face is a trapezoid: W wide at the eave, W − 2·dd wide where it
 * meets the gable wall, dd deep. Plan area dd·(W − dd).
 */
export function calcDutchGable(spec: RoofSpec): RoofResult {
  const { L, W } = dims(spec);
  const a = rad(spec.pitchDeg);
  const dd = spec.dutchGableDepthM ?? 0;

  if (!(dd > 0 && dd < W / 2)) {
    throw new InvalidSpecError(
      `Dutch gable depth must be between 0 and ${(W / 2).toFixed(2)} m ` +
        `(half the width), got ${dd} m.`,
    );
  }
  if (L - 2 * dd <= 0) {
    throw new InvalidSpecError(
      `Dutch gable depth ${dd} m leaves no ridge on a ${L} m long roof.`,
    );
  }

  const cos = Math.cos(a);
  const tan = Math.tan(a);
  const apexH = (W / 2) * tan;
  const gableFootH = dd * tan;

  const hipPlan = dd * (W - dd);
  const hipArea = hipPlan / cos;
  const sideArea = (L * W - 2 * hipPlan) / 2 / cos;
  const hipLen = Math.hypot(dd, dd, dd * tan);

  const rx0 = dd;
  const rx1 = L - dd;

  return {
    totalAreaM2: 2 * sideArea + 2 * hipArea,
    ridgeLengthM: L - 2 * dd,
    hipLengthM: 4 * hipLen,
    hipCount: 4,
    valleyLengthM: 0,
    valleyCount: 0,
    rakeLeftM: (W - 2 * dd) / cos,
    rakeRightM: (W - 2 * dd) / cos,
    // Hipped all round, so the eave runs the full perimeter.
    eavesPerimeterM: 2 * (L + W),
    apexHeightM: apexH,
    faces: [
      /*
       * The long slope reaches the EAVE, not the gable foot: below the gable
       * the roof carries on down between the two end hips. Starting the ring
       * at the gable foot drew only the upper trapezoid — 44 m² of a 78 m²
       * face — while the take-off beside it counted the whole thing.
       */
      {
        id: 'front_slope',
        areaM2: sideArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [L, 0, 0],
          [rx1, dd, gableFootH],
          [rx1, W / 2, apexH],
          [rx0, W / 2, apexH],
          [rx0, dd, gableFootH],
        ],
      },
      {
        id: 'back_slope',
        areaM2: sideArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, W, 0],
          [L, W, 0],
          [rx1, W - dd, gableFootH],
          [rx1, W / 2, apexH],
          [rx0, W / 2, apexH],
          [rx0, W - dd, gableFootH],
        ],
      },
      {
        id: 'left_hip',
        areaM2: hipArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [0, W, 0],
          [rx0, W - dd, gableFootH],
          [rx0, dd, gableFootH],
        ],
      },
      {
        id: 'right_hip',
        areaM2: hipArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [L, 0, 0],
          [L, W, 0],
          [rx1, W - dd, gableFootH],
          [rx1, dd, gableFootH],
        ],
      },
    ],
  };
}

/* --------------------------------------------------------------- mansard */

/**
 * Mansard — hipped all round, with a steep lower band and a shallow upper roof.
 *
 * `lowerRunM` (b) is the plan depth of the steep band, `upperPitchDeg` the
 * pitch above the break. The upper roof is an ordinary hip over the inner
 * rectangle (L − 2b) × (W − 2b), which is why its ridge comes out as L − W:
 * both dimensions shrink by the same 2b.
 */
export function calcMansard(spec: RoofSpec): RoofResult {
  const { L, W } = dims(spec);
  const lower = rad(spec.pitchDeg);
  const upperDeg = spec.upperPitchDeg ?? spec.pitchDeg / 2;
  const upper = rad(upperDeg);
  const b = spec.lowerRunM ?? 0;

  if (!(upperDeg > 0 && upperDeg < 90)) {
    throw new InvalidSpecError(
      `Upper pitch must be between 1° and 89°, got ${upperDeg}°.`,
    );
  }
  if (!(b > 0 && b < W / 2)) {
    throw new InvalidSpecError(
      `Lower run must be between 0 and ${(W / 2).toFixed(2)} m ` +
        `(half the width), got ${b} m.`,
    );
  }
  if (upperDeg >= spec.pitchDeg) {
    throw new InvalidSpecError(
      `A mansard has a steep lower band and a shallow upper roof, but the ` +
        `upper pitch ${upperDeg}° is not below the lower ${spec.pitchDeg}°.`,
    );
  }

  const innerL = L - 2 * b;
  const innerW = W - 2 * b;

  const lowerPlan = L * W - innerL * innerW;
  const lowerArea = lowerPlan / Math.cos(lower);
  const upperArea = (innerL * innerW) / Math.cos(upper);

  const lowerRise = b * Math.tan(lower);
  const upperRise = (innerW / 2) * Math.tan(upper);

  const lowerHip = Math.hypot(b, b, lowerRise);
  const upperHip = Math.hypot(innerW / 2, innerW / 2, upperRise);

  const breakZ = lowerRise;
  const apexH = lowerRise + upperRise;
  const rx0 = b + innerW / 2;
  const rx1 = L - b - innerW / 2;

  /*
   * The band split four ways, and the hip above it split into slopes and
   * ends. Every one is derived from a plan area, so the four and the four
   * still add up to `lowerArea` and `upperArea`.
   */
  const lowerLongArea = (b * (L - b)) / Math.cos(lower);
  const lowerEndArea = (b * (W - b)) / Math.cos(lower);
  const upperSlopeArea =
    (((2 * innerL - innerW) * innerW) / 4) / Math.cos(upper);
  const upperHipArea = ((innerW * innerW) / 4) / Math.cos(upper);

  return {
    totalAreaM2: lowerArea + upperArea,
    ridgeLengthM: innerL - innerW,
    hipLengthM: 4 * lowerHip + 4 * upperHip,
    hipCount: 8,
    valleyLengthM: 0,
    valleyCount: 0,
    rakeLeftM: 0,
    rakeRightM: 0,
    eavesPerimeterM: 2 * (L + W),
    apexHeightM: apexH,
    // The horizontal line where the pitch changes, all the way round.
    breakLineM: 2 * (innerL + innerW),
    faces: [
      /*
       * Eight faces, not three. A mansard is hipped all the way round, so the
       * steep band is four trapezoids and the shallow roof above it is an
       * ordinary hip — two slopes and two end hips. One `lower_band` face
       * carrying the area of all four, and an `upperArea / 2` slope carrying
       * the end hips as well, described a roof nobody could build.
       */
      {
        id: 'lower_front',
        areaM2: lowerLongArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [L, 0, 0],
          [L - b, b, breakZ],
          [b, b, breakZ],
        ],
      },
      {
        id: 'lower_back',
        areaM2: lowerLongArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, W, 0],
          [L, W, 0],
          [L - b, W - b, breakZ],
          [b, W - b, breakZ],
        ],
      },
      {
        id: 'lower_left',
        areaM2: lowerEndArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [0, W, 0],
          [b, W - b, breakZ],
          [b, b, breakZ],
        ],
      },
      {
        id: 'lower_right',
        areaM2: lowerEndArea,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [L, 0, 0],
          [L, W, 0],
          [L - b, W - b, breakZ],
          [L - b, b, breakZ],
        ],
      },
      {
        id: 'front_slope',
        areaM2: upperSlopeArea,
        slopeDeg: upperDeg,
        vertices: [
          [b, b, breakZ],
          [L - b, b, breakZ],
          [rx1, W / 2, apexH],
          [rx0, W / 2, apexH],
        ],
      },
      {
        id: 'back_slope',
        areaM2: upperSlopeArea,
        slopeDeg: upperDeg,
        vertices: [
          [b, W - b, breakZ],
          [L - b, W - b, breakZ],
          [rx1, W / 2, apexH],
          [rx0, W / 2, apexH],
        ],
      },
      {
        id: 'upper_left_hip',
        areaM2: upperHipArea,
        slopeDeg: upperDeg,
        vertices: [
          [b, b, breakZ],
          [b, W - b, breakZ],
          [rx0, W / 2, apexH],
        ],
      },
      {
        id: 'upper_right_hip',
        areaM2: upperHipArea,
        slopeDeg: upperDeg,
        vertices: [
          [L - b, b, breakZ],
          [L - b, W - b, breakZ],
          [rx1, W / 2, apexH],
        ],
      },
    ],
  };
}

/* --------------------------------------------------------------- gambrel */

/**
 * Gambrel (barn roof) — like a mansard, but gabled at the ends instead of
 * hipped, so the two pitches appear only on the long sides.
 */
export function calcGambrel(spec: RoofSpec): RoofResult {
  const { L, W } = dims(spec);
  const lower = rad(spec.pitchDeg);
  const upperDeg = spec.upperPitchDeg ?? spec.pitchDeg / 2;
  const upper = rad(upperDeg);
  const b = spec.lowerRunM ?? 0;

  if (!(upperDeg > 0 && upperDeg < 90)) {
    throw new InvalidSpecError(
      `Upper pitch must be between 1° and 89°, got ${upperDeg}°.`,
    );
  }
  if (!(b > 0 && b < W / 2)) {
    throw new InvalidSpecError(
      `Lower run must be between 0 and ${(W / 2).toFixed(2)} m ` +
        `(half the width), got ${b} m.`,
    );
  }
  if (upperDeg >= spec.pitchDeg) {
    throw new InvalidSpecError(
      `A gambrel has a steep lower band and a shallow upper roof, but the ` +
        `upper pitch ${upperDeg}° is not below the lower ${spec.pitchDeg}°.`,
    );
  }

  const innerW = W - 2 * b;
  const lowerArea = (2 * L * b) / Math.cos(lower);
  const upperArea = (L * innerW) / Math.cos(upper);

  const lowerRise = b * Math.tan(lower);
  const upperRise = (innerW / 2) * Math.tan(upper);
  const apexH = lowerRise + upperRise;

  // Each end carries two lower segments and two upper ones.
  const rake = (2 * b) / Math.cos(lower) + innerW / Math.cos(upper);

  return {
    totalAreaM2: lowerArea + upperArea,
    ridgeLengthM: L,
    hipLengthM: 0,
    hipCount: 0,
    valleyLengthM: 0,
    valleyCount: 0,
    rakeLeftM: rake,
    rakeRightM: rake,
    eavesPerimeterM: 2 * L,
    apexHeightM: apexH,
    breakLineM: 2 * L,
    faces: [
      /*
       * The steep band runs down BOTH long sides, so it is two faces. One
       * face claiming the area of two drew half a roof beside a number for
       * the whole of it.
       */
      {
        id: 'lower_front',
        areaM2: lowerArea / 2,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [L, 0, 0],
          [L, b, lowerRise],
          [0, b, lowerRise],
        ],
      },
      {
        id: 'lower_back',
        areaM2: lowerArea / 2,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, W, 0],
          [L, W, 0],
          [L, W - b, lowerRise],
          [0, W - b, lowerRise],
        ],
      },
      {
        id: 'front_slope',
        areaM2: upperArea / 2,
        slopeDeg: upperDeg,
        vertices: [
          [0, b, lowerRise],
          [L, b, lowerRise],
          [L, W / 2, apexH],
          [0, W / 2, apexH],
        ],
      },
      {
        id: 'back_slope',
        areaM2: upperArea / 2,
        slopeDeg: upperDeg,
        vertices: [
          [0, W - b, lowerRise],
          [L, W - b, lowerRise],
          [L, W / 2, apexH],
          [0, W / 2, apexH],
        ],
      },
    ],
  };
}

/* -------------------------------------------------------------- sawtooth */

/**
 * Sawtooth — a row of identical shed roofs, each with a vertical face above
 * the gutter. The classic factory roof: the vertical faces are glazed and
 * face away from the sun.
 *
 * `bayCount` (n) bays run across the width, so each is W/n deep and L long.
 */
export function calcSawtooth(spec: RoofSpec): RoofResult {
  const { L, W } = dims(spec);
  const a = rad(spec.pitchDeg);
  const n = spec.bayCount ?? 0;

  if (!Number.isInteger(n) || n < 2) {
    throw new InvalidSpecError(
      `A sawtooth roof needs at least 2 bays, got ${n}. One bay is a shed roof.`,
    );
  }

  const bay = W / n;
  const area = (L * W) / Math.cos(a);
  const rise = bay * Math.tan(a);

  const faces: Face[] = Array.from({ length: n }, (_, i) => ({
    id: 'shed_plane' as const,
    areaM2: area / n,
    slopeDeg: spec.pitchDeg,
    vertices: [
      [0, i * bay, 0],
      [L, i * bay, 0],
      [L, (i + 1) * bay, rise],
      [0, (i + 1) * bay, rise],
    ] as [number, number, number][],
  }));

  return {
    totalAreaM2: area,
    // The top of each bay, where the vertical glazing starts.
    ridgeLengthM: n * L,
    hipLengthM: 0,
    hipCount: 0,
    // Every bay drains into a gutter at its foot.
    valleyLengthM: (n - 1) * L,
    valleyCount: n - 1,
    rakeLeftM: (W / Math.cos(a)) / 1,
    rakeRightM: (W / Math.cos(a)) / 1,
    eavesPerimeterM: L,
    apexHeightM: rise,
    // The glazed vertical faces — the reason for the shape.
    verticalFaceAreaM2: n * L * rise,
    faces,
  };
}

/* ---------------------------------------------------------------- turret */

/**
 * Turret — a spire over a regular polygon.
 *
 * `sides` (n) is the number of sides; the footprint is inscribed in a circle
 * of diameter W. The pitch is measured on a face, from the middle of an edge
 * up to the apex, so the height is the apothem times tan θ.
 */
export function calcTurret(spec: RoofSpec): RoofResult {
  const { W } = dims(spec);
  const a = rad(spec.pitchDeg);
  const n = spec.sides ?? 0;

  if (!Number.isInteger(n) || n < 3) {
    throw new InvalidSpecError(`A turret needs at least 3 sides, got ${n}.`);
  }

  const R = W / 2;
  const apothem = R * Math.cos(Math.PI / n);
  const side = 2 * R * Math.sin(Math.PI / n);

  const planArea = 0.5 * n * R * R * Math.sin((2 * Math.PI) / n);
  const area = planArea / Math.cos(a);
  const apexH = apothem * Math.tan(a);

  // A hip runs from each vertex to the apex: plan length R, rise apexH.
  const hipLen = Math.hypot(R, apexH);

  const faces: Face[] = Array.from({ length: n }, (_, i) => {
    const t0 = (2 * Math.PI * i) / n;
    const t1 = (2 * Math.PI * (i + 1)) / n;
    return {
      id: 'turret_face' as const,
      areaM2: area / n,
      slopeDeg: spec.pitchDeg,
      vertices: [
        [R + R * Math.cos(t0), R + R * Math.sin(t0), 0],
        [R + R * Math.cos(t1), R + R * Math.sin(t1), 0],
        [R, R, apexH],
      ] as [number, number, number][],
    };
  });

  return {
    totalAreaM2: area,
    ridgeLengthM: 0,
    hipLengthM: n * hipLen,
    hipCount: n,
    valleyLengthM: 0,
    valleyCount: 0,
    rakeLeftM: 0,
    rakeRightM: 0,
    eavesPerimeterM: n * side,
    apexHeightM: apexH,
    faces,
  };
}
