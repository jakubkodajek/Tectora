/* Geometry edits the canvas offers, kept apart from the drawing code.
 *
 * These are the operations a roofer reaches for when working from a drawing
 * rather than by eye: type a length, step a given distance in a given
 * direction. They are pure functions over the point list, which is what makes
 * them testable without a browser.
 */

import type { EdgeType } from '@tectora/core';

export type Point = [number, number];

export type Outline = {
  points: Point[];
  edgeTypes: EdgeType[];
  closed: boolean;
};

/** Millimetre, in metres. Nothing finer has meaning on a building. */
const MM = 0.001;

const round = (v: number): number => Math.round(v / MM) * MM;

export const edgeLength = (o: Outline, i: number): number => {
  const a = o.points[i];
  const b = o.points[(i + 1) % o.points.length];
  return Math.hypot(b[0] - a[0], b[1] - a[1]);
};

/**
 * Sets the length of edge `i` by sliding its far end along the edge direction.
 *
 * The near end stays put on purpose: an edge is typed in while reading a
 * drawing left to right, so the point already placed is the one the user
 * trusts. The two neighbouring edges reshape to follow, which is what would
 * happen on paper too.
 */
export function setEdgeLength(o: Outline, i: number, lengthM: number): Outline {
  const n = o.points.length;
  if (i < 0 || i >= n) return o;
  if (!(lengthM > 0) || !Number.isFinite(lengthM)) return o;

  const a = o.points[i];
  const b = o.points[(i + 1) % n];
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const current = Math.hypot(dx, dy);
  // A zero-length edge has no direction to preserve, so there is nothing to do.
  if (current < MM) return o;

  const k = lengthM / current;
  const moved: Point = [round(a[0] + dx * k), round(a[1] + dy * k)];

  const points = [...o.points];
  points[(i + 1) % n] = moved;
  return { ...o, points };
}

export type Direction = 'up' | 'down' | 'left' | 'right';

const STEP: Record<Direction, Point> = {
  right: [1, 0],
  left: [-1, 0],
  up: [0, 1],
  down: [0, -1],
};

/**
 * Adds a point a given distance from the last one, in one of the four
 * directions. This is how a rectangular building gets drawn from a survey:
 * 12 right, 8 up, 12 left, close.
 */
export function addRelativePoint(
  o: Outline,
  direction: Direction,
  lengthM: number,
): Outline {
  if (!(lengthM > 0) || !Number.isFinite(lengthM)) return o;
  if (o.closed) return o;

  const [dx, dy] = STEP[direction];
  // The first point of an empty outline starts at the origin.
  const from: Point = o.points.length > 0 ? o.points[o.points.length - 1] : [0, 0];
  const next: Point = [round(from[0] + dx * lengthM), round(from[1] + dy * lengthM)];

  if (o.points.length === 0) {
    return { ...o, points: [from, next], edgeTypes: ['eave', 'eave'] };
  }
  return {
    ...o,
    points: [...o.points, next],
    edgeTypes: [...o.edgeTypes, 'eave'],
  };
}

/**
 * Turns every gable back into an eave.
 *
 * Used when an edit invalidates a gable — the engine will not fold a gable
 * over an edge that is no longer the end of a wing, and a roof the user cannot
 * compute is worse than one with the gables reset and a note saying so.
 */
export function revertGables(o: Outline): Outline {
  return { ...o, edgeTypes: o.edgeTypes.map(() => 'eave' as EdgeType) };
}

/** Which edges are currently gables — for telling the user what changed. */
export const gableEdges = (o: Outline): number[] =>
  o.edgeTypes.flatMap((t, i) => (t === 'gable' ? [i] : []));
