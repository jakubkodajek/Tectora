/* Dormers.
 *
 * A dormer is a sub-model attached to a host roof face. The procedure is the
 * same for every type:
 *
 *   1. The dormer stands on the host face and protrudes from it.
 *   2. Its own roof adds area.
 *   3. Where it meets the host face, a VALLEY is formed.
 *   4. The plan area the dormer covered is removed from the host face.
 *   5. The front and the cheeks are vertical walls — not roof area, but they
 *      do need flashing.
 *
 * A dormer is given in the host face's own coordinates: `alongM` is the
 * offset along that face's eave, `widthM` the dormer width and `depthM` how
 * far it reaches up the slope. The user therefore has nothing to convert.
 */

import { signedArea, type Point } from './geom2d.ts';
import { visibleArea } from './polygon-clip.ts';
import type { RoofFace } from './roof-faces.ts';

export type DormerKind =
  | 'shed'        // Schleppgaube
  | 'gable'       // Satteldachgaube
  | 'hip'         // Walmgaube
  | 'half_hip'    // Krüppelwalmgaube
  | 'triangular'; // Dreieckgaube

/**
 * Every supported dormer kind.
 *
 * Display names belong to the presentation layer, not here — the web app
 * holds the Czech labels shown to roofers.
 */
export const DORMER_KINDS: readonly DormerKind[] = [
  'shed',
  'gable',
  'hip',
  'half_hip',
  'triangular',
];

export type Dormer = {
  kind: DormerKind;
  /** Index of the roof face the dormer stands on. */
  faceIndex: number;
  /** Offset along the host face's eave edge [m]. */
  alongM: number;
  /** Width of the dormer [m]. */
  widthM: number;
  /** How far it reaches up the host face's slope [m]. */
  depthM: number;
  /** Pitch of the dormer roof [°]. */
  pitchDeg: number;
  /** Height of the front wall above the host face [m]. */
  frontHeightM: number;
};

export type DormerResult = {
  kind: DormerKind;
  /** True sloped area of the dormer roof [m²]. */
  roofAreaM2: number;
  /** Plan area the dormer covered on the host face [m²]. */
  footprintAreaM2: number;
  /** Sloped area the dormer removed from the host face [m²]. */
  hostRemovedAreaM2: number;
  /** Valley length where it joins the host face [m]. */
  valleyLengthM: number;
  /** Ridge length of the dormer [m]. */
  ridgeLengthM: number;
  /** Hip length of the dormer [m]. */
  hipLengthM: number;
  /** Eave length of the dormer [m]. */
  eaveLengthM: number;
  /** Area of the vertical walls — front and cheeks [m²]. */
  wallAreaM2: number;
  /** Footprint of the dormer in project coordinates. */
  footprint: Point[];
};

export class DormerError extends Error {}

const rad = (d: number) => (d * Math.PI) / 180;

/**
 * Computes a single dormer on the given host face.
 *
 * @param host       the face the dormer stands on
 * @param eaveOrigin start of the host face's eave edge
 * @param eaveDir    unit direction of the host face's eave edge
 * @param upDir      unit direction up the slope (into the face, in plan)
 */
export function calculateDormer(
  d: Dormer,
  host: RoofFace,
  eaveOrigin: Point,
  eaveDir: Point,
  upDir: Point,
): DormerResult {
  if (!(d.widthM > 0)) throw new DormerError('Dormer width must be positive.');
  if (!(d.depthM > 0)) throw new DormerError('Dormer depth must be positive.');
  if (!(d.frontHeightM > 0)) {
    throw new DormerError('Dormer front height must be positive.');
  }
  if (!(d.pitchDeg > 0 && d.pitchDeg < 90)) {
    throw new DormerError(
      `Dormer pitch must be between 1° and 89°, got ${d.pitchDeg}°.`,
    );
  }

  const w = d.widthM;
  const dp = d.depthM;

  // Dormer footprint on the host face: a rectangle w wide and dp deep,
  // offset by alongM along the eave.
  const at = (a: number, u: number): Point => [
    eaveOrigin[0] + eaveDir[0] * a + upDir[0] * u,
    eaveOrigin[1] + eaveDir[1] * a + upDir[1] * u,
  ];
  const footprint: Point[] = [
    at(d.alongM, 0),
    at(d.alongM + w, 0),
    at(d.alongM + w, dp),
    at(d.alongM, dp),
  ];

  const footprintAreaM2 = Math.abs(signedArea(footprint));

  // How much of the host face the dormer covered. Computed in plan and then
  // converted using the host pitch — the dormer may overhang its edge.
  const hostPlanTotal = host.planAreaM2;
  const hostPlanLeft = visibleArea(host.outline, [footprint]);
  const coveredPlan = Math.max(0, hostPlanTotal - hostPlanLeft);
  const hostRemovedAreaM2 = coveredPlan / Math.cos(rad(host.pitchDeg));

  if (coveredPlan < footprintAreaM2 * 0.99) {
    throw new DormerError(
      'The dormer sticks out beyond the roof face it stands on. ' +
        'Make it smaller or move it closer to the middle.',
    );
  }

  const cosD = Math.cos(rad(d.pitchDeg));
  const tanD = Math.tan(rad(d.pitchDeg));

  let roofAreaM2 = 0;
  let ridgeLengthM = 0;
  let hipLengthM = 0;
  let valleyLengthM = 0;
  const eaveLengthM = w;
  let wallAreaM2 = 0;

  // Rise of the dormer ridge above its own eave.
  const rise = dp * tanD;

  switch (d.kind) {
    case 'shed': {
      // A single plane running from the front to the back. Valleys form on
      // both cheeks.
      roofAreaM2 = (w * dp) / cosD;
      const slopeLen = dp / cosD;
      valleyLengthM = 2 * slopeLen;
      wallAreaM2 =
        w * d.frontHeightM + // front
        2 * (d.frontHeightM * dp + 0.5 * rise * dp); // cheeks (trapezoid)
      break;
    }
    case 'gable': {
      // Two planes with a ridge on the axis, perpendicular to the eave.
      roofAreaM2 = (w * dp) / cosD;
      ridgeLengthM = dp;
      valleyLengthM = (2 * Math.hypot(dp, w / 2)) / cosD;
      // The front is a triangular gable above a rectangular wall.
      wallAreaM2 = w * d.frontHeightM + 0.25 * w * w * tanD;
      break;
    }
    case 'hip': {
      // Three planes: two cheeks and a front hip.
      roofAreaM2 = (w * dp) / cosD;
      ridgeLengthM = Math.max(0, dp - w / 2);
      hipLengthM = 2 * Math.hypot(w / 2, w / 2, (w / 2) * tanD);
      valleyLengthM = (2 * Math.hypot(dp, w / 2)) / cosD;
      wallAreaM2 = w * d.frontHeightM; // the hip replaced the gable
      break;
    }
    case 'half_hip': {
      roofAreaM2 = (w * dp) / cosD;
      ridgeLengthM = Math.max(0, dp - w / 4);
      hipLengthM = 2 * Math.hypot(w / 4, w / 4, (w / 4) * tanD);
      valleyLengthM = (2 * Math.hypot(dp, w / 2)) / cosD;
      /*
       * The front wall is the upright rectangle plus what is LEFT of the
       * gable triangle after the half-hip cuts its top off — a trapezoid, not
       * the cut-off piece.
       *
       * The full triangle is 0.25·w²·tanθ. The hip runs w/4, so it cuts at
       * half the triangle's height, and the similar triangle it removes is
       * 0.0625·w²·tanθ. What remains is the difference. The code had the
       * removed piece, which is 20 % under on the cladding for that face.
       */
      wallAreaM2 = w * d.frontHeightM + 0.1875 * w * w * tanD;
      break;
    }
    case 'triangular': {
      // No vertical front — two planes meet directly at a point.
      roofAreaM2 = (w * dp) / cosD;
      ridgeLengthM = 0;
      valleyLengthM = (2 * Math.hypot(dp, w / 2)) / cosD;
      wallAreaM2 = 0;
      break;
    }
  }

  return {
    kind: d.kind,
    roofAreaM2,
    footprintAreaM2,
    hostRemovedAreaM2,
    valleyLengthM,
    ridgeLengthM,
    hipLengthM,
    eaveLengthM,
    wallAreaM2,
    footprint,
  };
}

/** Totals across every dormer of a project. */
export type DormerTotals = {
  count: number;
  /** How much area the dormers ADDED [m²]. */
  addedAreaM2: number;
  /** How much they removed from their host faces [m²]. */
  removedAreaM2: number;
  /** Net difference against a roof without dormers [m²]. */
  netAreaM2: number;
  valleyLengthM: number;
  ridgeLengthM: number;
  hipLengthM: number;
  eaveLengthM: number;
  wallAreaM2: number;
  items: DormerResult[];
};

export function sumDormers(items: readonly DormerResult[]): DormerTotals {
  const added = items.reduce((s, d) => s + d.roofAreaM2, 0);
  const removed = items.reduce((s, d) => s + d.hostRemovedAreaM2, 0);
  return {
    count: items.length,
    addedAreaM2: added,
    removedAreaM2: removed,
    netAreaM2: added - removed,
    valleyLengthM: items.reduce((s, d) => s + d.valleyLengthM, 0),
    ridgeLengthM: items.reduce((s, d) => s + d.ridgeLengthM, 0),
    hipLengthM: items.reduce((s, d) => s + d.hipLengthM, 0),
    eaveLengthM: items.reduce((s, d) => s + d.eaveLengthM, 0),
    wallAreaM2: items.reduce((s, d) => s + d.wallAreaM2, 0),
    items: [...items],
  };
}
