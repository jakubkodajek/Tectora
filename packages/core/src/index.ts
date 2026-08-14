/* @tectora/core — Tectora's calculation engine.
 *
 * Plain TypeScript with no dependencies; runs in the browser and on the server.
 *
 * It provides:
 *   - exact closed-form formulas for rectangular templates
 *   - an own straight skeleton (weighted too) for any simple polygon
 *   - holes in the footprint, gables, dormers
 *   - splitting into roof faces, edge classification and a bill of quantities
 *   - occlusion between buildings of different heights
 *
 * Every computation verifies its own geometric invariants afterwards. When
 * they do not hold it throws instead of returning a wrong number — material
 * gets ordered from these figures. See README.md for details.
 */

export * from './geom2d.ts';
export * from './footprint.ts';

/**
 * Straight skeleton of any simple polygon.
 *
 * An own implementation, not a port — both of the ones available in the
 * desktop version produced wrong results on non-convex shapes.
 *
 * Every computation is followed by a self-check against the definition. When
 * the result does not hold up, the function throws `RoofGenerationError`
 * instead of returning bad numbers. Verified on a corpus of thousands of
 * random polygons — see test/skeleton-corpus.test.ts.
 */
export {
  skeletonize,
  skeletonizeUnchecked,
  RoofGenerationError,
  type EdgeWeight,
  type SkeletonGraph,
  type SkeletonNode,
  type SkeletonArc,
} from './straight-skeleton.ts';

export {
  checkSkeleton,
  distanceToBoundary,
  edgesAtDistance,
  isConvex,
  type Violation,
} from './skeleton-check.ts';

/** Bill of quantities: edge classification, areas, counts. */
export {
  measureRoof,
  measureFromSkeleton,
  MeasureError,
  type RoofMeasures,
  type ClassifiedSegment,
  type SegmentKind,
} from './roof-measures.ts';

/** Gables — folding the skeleton over a gable edge. */
export { foldGables, GableNotSupportedError, type FoldedSkeleton } from './gable.ts';

/** Splitting the skeleton into individual roof faces. */
export {
  buildRoofFaces,
  FaceBuildError,
  type RoofFace,
} from './roof-faces.ts';

/** Dormers — a sub-model on a host roof face. */
/** The persisted project shape — shared by the editor, MCP and the listing. */
export {
  parseProjectData,
  projectEditorPath,
  PROJECT_QUERY_PARAM,
  singleBuilding,
  firstBuilding,
  EMPTY_BUILDING,
  PROJECT_DATA_VERSION,
  type ProjectData,
  type BuildingData,
  type ProjectResult,
} from './project-data.ts';

/** Adding a project up — one implementation for the editor and for MCP. */
export {
  summariseProject,
  measureBuilding,
  type ProjectTotals,
  type BuildingOutcome,
} from './project-totals.ts';

export {
  calculateDormer,
  sumDormers,
  DormerError,
  DORMER_KINDS,
  type Dormer,
  type DormerKind,
  type DormerResult,
  type DormerTotals,
} from './dormer.ts';

/** Polygon clipping — the basis for occlusion between buildings. */
export {
  triangulate,
  clipByConvex,
  intersectionArea,
  visibleArea,
  TriangulationError,
} from './polygon-clip.ts';

/**
 * A project of several buildings. Handles occlusion: when one roof stands
 * above another, the area beneath the taller one is counted only once.
 */
export {
  calculateDesign,
  DesignError,
  type Building,
  type BuildingResult,
  type DesignResult,
} from './design.ts';

import {
  calcButterfly,
  calcDutchGable,
  calcFlat,
  calcGambrel,
  calcHalfHip,
  calcMansard,
  calcSawtooth,
  calcTurret,
} from './templates-extra.ts';

export type RoofTemplateId =
  | 'shed'
  | 'gable'
  | 'hip'
  | 'pyramid'
  | 'flat'
  | 'butterfly'
  | 'half_hip'
  | 'dutch_gable'
  | 'mansard'
  | 'gambrel'
  | 'sawtooth'
  | 'turret';

export type Vertex3D = readonly [number, number, number];

/**
 * Identifier of a roof face within a template.
 *
 * These are stable keys, not display text — the presentation layer maps them
 * to whatever language the user reads.
 */
export type FaceId =
  | 'shed_plane'
  | 'front_slope'
  | 'back_slope'
  | 'left_hip'
  | 'right_hip'
  | 'south'
  | 'north'
  | 'west'
  | 'east'
  /* A mansard is hipped all round and a gambrel gabled at the ends, so the
     steep band is four faces on one and two on the other. `lower_band` is
     gone: it used to be one face carrying the area of several, which is a
     drawing that cannot be reconciled with its own take-off. */
  | 'lower_front'
  | 'lower_back'
  | 'lower_left'
  | 'lower_right'
  | 'upper_left_hip'
  | 'upper_right_hip'
  | 'turret_face';

export type Face = {
  id: FaceId;
  areaM2: number;
  slopeDeg: number;
  vertices: Vertex3D[];
};

export type RoofSpec = {
  type: RoofTemplateId;
  /** Longer footprint dimension between wall faces, m. */
  lengthM: number;
  /** Shorter footprint dimension between wall faces, m. */
  widthM: number;
  /** Main pitch, degrees, 0 < pitch < 90. */
  pitchDeg: number;
  /** Back-slope pitch for an asymmetric gable roof. Null = symmetric. */
  pitchBackDeg?: number | null;
  /** Eave overhang beyond the wall face, m, on every side. */
  eaveOverhangM?: number;

  /* --- parameters used by a single template each --- */

  /** Half-hip: how far the hip reaches in from each end, m. */
  halfHipDepthM?: number;
  /** Dutch gable: plan depth of the hip before the gable wall takes over, m. */
  dutchGableDepthM?: number;
  /** Mansard and gambrel: plan depth of the steep lower band, m. */
  lowerRunM?: number;
  /** Mansard and gambrel: pitch above the break, degrees. Must be shallower. */
  upperPitchDeg?: number;
  /** Sawtooth: how many bays. */
  bayCount?: number;
  /** Turret: how many sides the polygon has. */
  sides?: number;
};

export type RoofResult = {
  totalAreaM2: number;
  ridgeLengthM: number;
  hipLengthM: number;
  hipCount: number;
  valleyLengthM: number;
  valleyCount: number;
  /** Left rake (verge) edge, m. */
  rakeLeftM: number;
  /** Right rake (verge) edge, m. */
  rakeRightM: number;
  eavesPerimeterM: number;
  /** Ridge height above the eave, m. */
  apexHeightM: number;
  /**
   * Horizontal line where the pitch changes, m. Only a mansard and a gambrel
   * have one; it needs its own flashing, so it is reported separately.
   */
  breakLineM?: number;
  /**
   * Glazed vertical faces, m². Only a sawtooth has them — they are the whole
   * point of the shape and belong in the take-off.
   */
  verticalFaceAreaM2?: number;
  faces: Face[];
};

export class InvalidSpecError extends Error {}

const rad = (deg: number) => (deg * Math.PI) / 180;

function validate(spec: RoofSpec): void {
  if (!(spec.lengthM > 0)) {
    throw new InvalidSpecError(`Length must be greater than 0, got ${spec.lengthM}.`);
  }
  if (!(spec.widthM > 0)) {
    throw new InvalidSpecError(`Width must be greater than 0, got ${spec.widthM}.`);
  }
  if (!(spec.pitchDeg > 0 && spec.pitchDeg < 90)) {
    throw new InvalidSpecError(
      `Pitch must be between 1° and 89°, got ${spec.pitchDeg}°.`,
    );
  }
  const back = spec.pitchBackDeg;
  if (back != null && !(back > 0 && back < 90)) {
    throw new InvalidSpecError(
      `Back-slope pitch must be between 1° and 89°, got ${back}°.`,
    );
  }
  if ((spec.eaveOverhangM ?? 0) < 0) {
    throw new InvalidSpecError('Eave overhang must not be negative.');
  }
  if (spec.type === 'pyramid' && Math.abs(spec.lengthM - spec.widthM) > 1e-9) {
    throw new InvalidSpecError(
      `A pyramid roof requires a square footprint, got ${spec.lengthM} × ${spec.widthM} m.`,
    );
  }
}

/** Roof dimensions including overhangs — the roof is larger than the walls. */
function roofDims(spec: RoofSpec): { L: number; W: number } {
  const o = spec.eaveOverhangM ?? 0;
  return { L: spec.lengthM + 2 * o, W: spec.widthM + 2 * o };
}

export function calculate(spec: RoofSpec): RoofResult {
  validate(spec);
  switch (spec.type) {
    case 'shed':
      return calcShed(spec);
    case 'gable':
      return calcGable(spec);
    case 'hip':
      return calcHip(spec);
    case 'pyramid':
      return calcPyramid(spec);
    case 'flat':
      return calcFlat(spec);
    case 'butterfly':
      return calcButterfly(spec);
    case 'half_hip':
      return calcHalfHip(spec);
    case 'dutch_gable':
      return calcDutchGable(spec);
    case 'mansard':
      return calcMansard(spec);
    case 'gambrel':
      return calcGambrel(spec);
    case 'sawtooth':
      return calcSawtooth(spec);
    case 'turret':
      return calcTurret(spec);
  }
}

function calcShed(spec: RoofSpec): RoofResult {
  const { L, W } = roofDims(spec);
  const a = rad(spec.pitchDeg);
  const apexH = W * Math.tan(a);
  const slopeLen = W / Math.cos(a);
  const area = L * slopeLen;

  return {
    totalAreaM2: area,
    ridgeLengthM: 0,
    hipLengthM: 0,
    hipCount: 0,
    valleyLengthM: 0,
    valleyCount: 0,
    rakeLeftM: slopeLen,
    rakeRightM: slopeLen,
    eavesPerimeterM: 2 * L,
    apexHeightM: apexH,
    faces: [
      {
        id: 'shed_plane',
        areaM2: area,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [L, 0, 0],
          [L, W, apexH],
          [0, W, apexH],
        ],
      },
    ],
  };
}

function calcGable(spec: RoofSpec): RoofResult {
  const { L, W } = roofDims(spec);
  const af = rad(spec.pitchDeg);
  const ab = rad(spec.pitchBackDeg ?? spec.pitchDeg);

  // The ridge sits where both slopes reach the same height:
  //   h = yApex·tan(af) = (W − yApex)·tan(ab)
  const yApex = (W * Math.tan(ab)) / (Math.tan(af) + Math.tan(ab));
  const apexH = yApex * Math.tan(af);

  const slopeF = yApex / Math.cos(af);
  const slopeB = (W - yApex) / Math.cos(ab);
  const areaF = L * slopeF;
  const areaB = L * slopeB;
  const rake = slopeF + slopeB;

  return {
    totalAreaM2: areaF + areaB,
    ridgeLengthM: L,
    hipLengthM: 0,
    hipCount: 0,
    valleyLengthM: 0,
    valleyCount: 0,
    rakeLeftM: rake,
    rakeRightM: rake,
    eavesPerimeterM: 2 * L,
    apexHeightM: apexH,
    faces: [
      {
        id: 'front_slope',
        areaM2: areaF,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [L, 0, 0],
          [L, yApex, apexH],
          [0, yApex, apexH],
        ],
      },
      {
        id: 'back_slope',
        areaM2: areaB,
        slopeDeg: (ab * 180) / Math.PI,
        vertices: [
          [0, W, 0],
          [L, W, 0],
          [L, yApex, apexH],
          [0, yApex, apexH],
        ],
      },
    ],
  };
}

function calcHip(spec: RoofSpec): RoofResult {
  let { L, W } = roofDims(spec);
  const a = rad(spec.pitchDeg);
  // The geometry requires L ≥ W, otherwise the ridge would come out negative.
  if (L < W) [L, W] = [W, L];

  const apexH = (W / 2) * Math.tan(a);
  const slopeLen = W / 2 / Math.cos(a);
  const ridgeLen = L - W;

  const trapezoid = ((L + (L - W)) / 2) * slopeLen;
  const triangle = 0.5 * W * slopeLen;
  const rx0 = W / 2;
  const rx1 = L - W / 2;
  const hipLen = Math.hypot(W / 2, W / 2, apexH);

  return {
    totalAreaM2: 2 * trapezoid + 2 * triangle,
    ridgeLengthM: ridgeLen,
    hipLengthM: 4 * hipLen,
    hipCount: 4,
    valleyLengthM: 0,
    valleyCount: 0,
    rakeLeftM: 0,
    rakeRightM: 0,
    eavesPerimeterM: 2 * L + 2 * W,
    apexHeightM: apexH,
    faces: [
      {
        id: 'front_slope',
        areaM2: trapezoid,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [L, 0, 0],
          [rx1, W / 2, apexH],
          [rx0, W / 2, apexH],
        ],
      },
      {
        id: 'back_slope',
        areaM2: trapezoid,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, W, 0],
          [L, W, 0],
          [rx1, W / 2, apexH],
          [rx0, W / 2, apexH],
        ],
      },
      {
        id: 'left_hip',
        areaM2: triangle,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [0, 0, 0],
          [0, W, 0],
          [rx0, W / 2, apexH],
        ],
      },
      {
        id: 'right_hip',
        areaM2: triangle,
        slopeDeg: spec.pitchDeg,
        vertices: [
          [L, 0, 0],
          [L, W, 0],
          [rx1, W / 2, apexH],
        ],
      },
    ],
  };
}

function calcPyramid(spec: RoofSpec): RoofResult {
  const { L, W } = roofDims(spec);
  const a = rad(spec.pitchDeg);
  const apexH = (L / 2) * Math.tan(a);
  const slopeLen = L / 2 / Math.cos(a);
  const triangle = 0.5 * L * slopeLen;
  const apex: Vertex3D = [L / 2, L / 2, apexH];
  const hipLen = Math.hypot(L / 2, L / 2, apexH);

  const face = (id: FaceId, v: Vertex3D[]): Face => ({
    id,
    areaM2: triangle,
    slopeDeg: spec.pitchDeg,
    vertices: v,
  });

  return {
    totalAreaM2: 4 * triangle,
    ridgeLengthM: 0,
    hipLengthM: 4 * hipLen,
    hipCount: 4,
    valleyLengthM: 0,
    valleyCount: 0,
    rakeLeftM: 0,
    rakeRightM: 0,
    eavesPerimeterM: 4 * L,
    apexHeightM: apexH,
    faces: [
      face('south', [[0, 0, 0], [L, 0, 0], apex]),
      face('north', [[0, W, 0], [L, W, 0], apex]),
      face('west', [[0, 0, 0], [0, W, 0], apex]),
      face('east', [[L, 0, 0], [L, W, 0], apex]),
    ],
  };
}

/** Every template the engine can compute. */
export const IMPLEMENTED_TEMPLATES: readonly RoofTemplateId[] = [
  'shed',
  'gable',
  'hip',
  'pyramid',
  'flat',
  'butterfly',
  'half_hip',
  'dutch_gable',
  'mansard',
  'gambrel',
  'sawtooth',
  'turret',
];

/**
 * A parameter a template needs beyond length, width and pitch.
 *
 * Declared here rather than in the interface so that a template and the form
 * that drives it cannot drift apart. The labels are not here: those are text a
 * roofer reads, and they belong to the presentation layer.
 */
export type TemplateParam = {
  key: keyof Pick<
    RoofSpec,
    | 'halfHipDepthM'
    | 'dutchGableDepthM'
    | 'lowerRunM'
    | 'upperPitchDeg'
    | 'bayCount'
    | 'sides'
  >;
  min: number;
  max: number;
  step: number;
  /** Sensible starting value, used when the form first opens. */
  initial: number;
  /** Whole numbers only — a roof cannot have three and a half bays. */
  integer?: boolean;
};

const HALF_HIP_DEPTH: TemplateParam = {
  key: 'halfHipDepthM', min: 0.1, max: 5, step: 0.1, initial: 1.5,
};
const DUTCH_DEPTH: TemplateParam = {
  key: 'dutchGableDepthM', min: 0.1, max: 5, step: 0.1, initial: 1.5,
};
const LOWER_RUN: TemplateParam = {
  key: 'lowerRunM', min: 0.5, max: 6, step: 0.1, initial: 2,
};
const UPPER_PITCH: TemplateParam = {
  key: 'upperPitchDeg', min: 1, max: 89, step: 1, initial: 25,
};

export const TEMPLATE_PARAMS: Record<RoofTemplateId, readonly TemplateParam[]> = {
  shed: [],
  gable: [],
  hip: [],
  pyramid: [],
  flat: [],
  butterfly: [],
  half_hip: [HALF_HIP_DEPTH],
  dutch_gable: [DUTCH_DEPTH],
  mansard: [LOWER_RUN, UPPER_PITCH],
  gambrel: [LOWER_RUN, UPPER_PITCH],
  sawtooth: [{ key: 'bayCount', min: 2, max: 20, step: 1, initial: 4, integer: true }],
  turret: [{ key: 'sides', min: 3, max: 16, step: 1, initial: 8, integer: true }],
};

/** Templates whose footprint must be square: length is taken from the width. */
export const SQUARE_FOOTPRINT: readonly RoofTemplateId[] = ['pyramid', 'turret'];

export function isImplemented(id: string): id is RoofTemplateId {
  return (IMPLEMENTED_TEMPLATES as readonly string[]).includes(id);
}
