// Edits of a building's walls: the height a wall edit keeps, the values
// the core's wall rules judge, and finding a wall again at its edit's turn.
import { buildingHeight, isGable, isMarker, type EdgeDef, type RoofPart } from "../core/types";

/**
 * A wall's eave height is not the building height: before an eave edit a
 * building without a height of its own keeps the one it shows (core
 * `RoofPart::freeze_height`, MCP update_edges does the same).
 */
export function freezeHeight(part: RoofPart, patch: Partial<EdgeDef>) {
  if ("eave_height" in patch && part.height == null) part.height = buildingHeight(part);
}

/** The wall values the core's wall rules judge (breaks, half-hip, eave height). */
export const WALL_RULED = new Set(["eave_height", "breaks", "half_hip"]);
/**
 * A change of the selected wall: the values, or a function that works
 * them out from the wall as it is at the edit's turn (a break or the
 * half-hip, so a value typed just before is never built over, audit r26
 * ERR-2501); an empty result is no edit.
 */
export type WallPatch = Partial<EdgeDef> | ((wall: EdgeDef) => Partial<EdgeDef>);
/** Where a wall was at the press, to find it again at its edit's turn (audit r26 HUNT-2501). */
export type WallAt = { edge: number; walls: number; start: { x: number; y: number } };
export function wallAt(part: RoofPart, edge: number): WallAt {
  const s = part.edges[edge]?.start;
  return { edge, walls: part.edges.length, start: { x: s?.x ?? NaN, y: s?.y ?? NaN } };
}
/**
 * The wall kept at the press in `part` as it is now: the same index while
 * the building has as many walls (a moved corner is the same wall), else
 * the wall starting where it started; -1 when the user removed it.
 */
export function findWall(part: RoofPart | undefined, at: WallAt): number {
  if (!part) return -1;
  if (part.edges.length === at.walls) return part.edges[at.edge] ? at.edge : -1;
  return part.edges.findIndex((e) => e.start.x === at.start.x && e.start.y === at.start.y);
}
/** "Apply to all": `patch` on every wall of `part` (a pitch not on gables and markers). */
export function patchAll(part: RoofPart, patch: Partial<EdgeDef>) {
  freezeHeight(part, patch);
  for (const e of part.edges) {
    if ("pitch_deg" in patch && (isGable(e) || isMarker(e))) continue;
    Object.assign(e, patch);
  }
}
