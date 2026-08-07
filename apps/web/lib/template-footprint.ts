/* From a template to a drawn footprint.
 *
 * The gallery computes a roof from a formula; the editor computes one from an
 * outline. "Edit the shape" is the door between them, and it only opens for
 * the shapes the drawn editor can honestly reproduce.
 *
 * A hip, a gable and a pyramid are nothing more than a rectangle with the
 * right edges marked, so they carry over exactly — same area, same ridge,
 * same everything. A mansard is not: its two pitches on one slope are
 * something the general engine has no way to express, and handing over a
 * plain hipped roof under the name of a mansard would be a quiet lie about
 * the numbers. Those templates keep their formula.
 */

import type { EdgeType, RoofTemplateId } from '@tectora/core';

export type SeededFootprint = {
  points: [number, number][];
  edgeTypes: EdgeType[];
};

/**
 * The outline for a template, or `null` if the drawn editor cannot express it.
 *
 * @param lengthM along x, @param widthM along y — as in the gallery form.
 */
export function footprintFor(
  id: RoofTemplateId,
  lengthM: number,
  widthM: number,
): SeededFootprint | null {
  if (!(lengthM > 0) || !(widthM > 0)) return null;

  const rectangle: [number, number][] = [
    [0, 0],
    [lengthM, 0],
    [lengthM, widthM],
    [0, widthM],
  ];

  switch (id) {
    case 'hip':
      return { points: rectangle, edgeTypes: ['eave', 'eave', 'eave', 'eave'] };

    case 'gable':
      // Eaves along the length, gables at the two ends — which is what a
      // gable roof is. The short edges are indices 1 and 3.
      return { points: rectangle, edgeTypes: ['eave', 'gable', 'eave', 'gable'] };

    case 'pyramid': {
      // Square by definition; the form keeps the two inputs equal, and this
      // does not depend on it having managed to.
      const side = Math.min(lengthM, widthM);
      return {
        points: [
          [0, 0],
          [side, 0],
          [side, side],
          [0, side],
        ],
        edgeTypes: ['eave', 'eave', 'eave', 'eave'],
      };
    }

    default:
      return null;
  }
}

/** Can this template be handed over to the editor without losing anything? */
export const canEditAsFootprint = (id: RoofTemplateId): boolean =>
  footprintFor(id, 1, 1) !== null;
