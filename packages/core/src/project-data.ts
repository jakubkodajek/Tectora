/* The persisted shape of a project — the single source of truth.
 *
 * Three parties read and write this: the editor in the browser, the MCP server
 * on behalf of an AI, and the library listing. If each carried its own idea of
 * the shape, they would drift apart the first time one of them changed. So the
 * shape lives here, in the engine, next to the types it is built from.
 *
 * It is VERSIONED and parsed defensively. What comes out of the database was
 * written by an older build, possibly by a different tool, and it must not be
 * trusted to be well-formed.
 *
 * The `buildings` array holds exactly one entry today. It is an array from the
 * start on purpose: a project of several buildings is planned, and adding the
 * array later would mean migrating every stored row.
 */

import type { Point } from './geom2d.ts';
import type { EdgeType } from './footprint.ts';
import type { Dormer, DormerKind } from './dormer.ts';

export const PROJECT_DATA_VERSION = 1;

export type BuildingData = {
  /** Shown when a project holds more than one building. */
  name?: string;
  /** The roof outline (eave edge), not the wall outline. */
  points: Point[];
  /** Type of each edge; same length as `points`. */
  edgeTypes: EdgeType[];
  pitchDeg: number;
  /** Wall height under the eave [m]. Used by the 3D view. */
  wallHeightM: number;
  /** Eave height above ground [m]. Decides which roof shades which. */
  eaveHeightM: number;
  /**
   * Whether the outline has been closed.
   *
   * Absent means yes — everything stored before this field existed is a
   * finished roof, and so is everything the MCP server saves. It is only ever
   * false while someone is still clicking an outline out in the editor, and
   * that is exactly the state that has to survive the round trip through
   * here: derived from the point count instead, the third point is
   * indistinguishable from a closed triangle and no fourth corner can ever
   * be added.
   */
  closed?: boolean;
  /** Pitch over each edge, or null to follow the building's own. */
  edgePitches?: (number | null)[];
  /** Dormers standing on this building's roof. */
  dormers?: Dormer[];
};

export type ProjectData = {
  version: number;
  buildings: BuildingData[];
};

/** Quantities cached alongside a project so a listing needs no recalculation. */
export type ProjectResult = {
  roofAreaM2: number;
  planAreaM2: number;
  ridgeM: number;
  hipCount: number;
  hipM: number;
  valleyCount: number;
  valleyM: number;
  eavesM: number;
  rakeM: number;
  apexHeightM: number;
};

export const EMPTY_BUILDING: BuildingData = {
  points: [],
  edgeTypes: [],
  pitchDeg: 35,
  wallHeightM: 2.5,
  eaveHeightM: 0,
};

const isPoint = (v: unknown): v is Point =>
  Array.isArray(v) &&
  v.length === 2 &&
  typeof v[0] === 'number' &&
  typeof v[1] === 'number' &&
  Number.isFinite(v[0]) &&
  Number.isFinite(v[1]);

const num = (v: unknown, fallback: number): number =>
  typeof v === 'number' && Number.isFinite(v) ? v : fallback;

const DORMER_KINDS: DormerKind[] = ['shed', 'gable', 'hip', 'half_hip', 'triangular'];

/** A stored dormer is only kept when every field it needs is really there. */
function isDormer(v: unknown): v is Dormer {
  const d = (v ?? {}) as Record<string, unknown>;
  return (
    DORMER_KINDS.includes(d.kind as DormerKind) &&
    typeof d.faceIndex === 'number' &&
    typeof d.alongM === 'number' &&
    typeof d.widthM === 'number' &&
    typeof d.depthM === 'number' &&
    typeof d.pitchDeg === 'number' &&
    typeof d.frontHeightM === 'number'
  );
}

function parseBuilding(raw: unknown): BuildingData {
  const o = (raw ?? {}) as Record<string, unknown>;
  const points = Array.isArray(o.points) ? o.points.filter(isPoint) : [];

  // Edge types must line up with the points one for one. A stored array of the
  // wrong length is repaired rather than rejected — the geometry is still
  // usable, and refusing to open a project over one stray entry helps nobody.
  const stored = Array.isArray(o.edgeTypes) ? o.edgeTypes : [];
  const edgeTypes: EdgeType[] = points.map((_, i) =>
    stored[i] === 'gable' ? 'gable' : 'eave',
  );

  const storedPitches = Array.isArray(o.edgePitches) ? o.edgePitches : null;
  const edgePitches = storedPitches
    ? points.map((_, i) => {
        const v = storedPitches[i];
        return typeof v === 'number' && v >= 1 && v <= 89 ? v : null;
      })
    : undefined;

  return {
    ...(typeof o.name === 'string' ? { name: o.name } : {}),
    points,
    edgeTypes,
    // Only an explicit `false` means unfinished. Anything stored before the
    // field existed, and anything the MCP server writes, is a whole roof.
    closed: o.closed === false ? false : points.length >= 3,
    ...(edgePitches ? { edgePitches } : {}),
    ...(Array.isArray(o.dormers) ? { dormers: o.dormers.filter(isDormer) } : {}),
    pitchDeg: num(o.pitchDeg, EMPTY_BUILDING.pitchDeg),
    wallHeightM: num(o.wallHeightM, EMPTY_BUILDING.wallHeightM),
    eaveHeightM: num(o.eaveHeightM, EMPTY_BUILDING.eaveHeightM),
  };
}

/**
 * Reads whatever the database holds and returns something usable.
 *
 * Never throws. An unopenable project is worse than an empty one — the user
 * would lose access to a row they could otherwise fix by redrawing.
 */
export function parseProjectData(raw: unknown): ProjectData {
  const o = (raw ?? {}) as Record<string, unknown>;

  // Version 0: a single flat building, which is what the first MCP builds
  // wrote. Recognised by `points` sitting at the top level.
  if (Array.isArray(o.points)) {
    return { version: PROJECT_DATA_VERSION, buildings: [parseBuilding(o)] };
  }

  const buildings = Array.isArray(o.buildings)
    ? o.buildings.map(parseBuilding)
    : [];

  return {
    version: PROJECT_DATA_VERSION,
    buildings: buildings.length > 0 ? buildings : [{ ...EMPTY_BUILDING }],
  };
}

/** The first building — the only one there is until multi-building lands. */
export const firstBuilding = (d: ProjectData): BuildingData =>
  d.buildings[0] ?? { ...EMPTY_BUILDING };

/** Wraps a single building into a storable project. */
export const singleBuilding = (b: BuildingData): ProjectData => ({
  version: PROJECT_DATA_VERSION,
  buildings: [b],
});

/**
 * The query parameter the editor opens a project from.
 *
 * It lives here because three places have to agree on it and two of them are
 * in different packages: the editor reads it, the library card links with it,
 * and the MCP server hands the user a URL built from it. They did not agree —
 * MCP built `?id=`, the editor read `?project=` — so every "Open in Tectora"
 * link an AI produced opened an empty editor, and drawing in it forked a
 * second project. A shared constant is the only thing that makes the next
 * rename impossible to get half-done.
 */
export const PROJECT_QUERY_PARAM = 'project';

/** Path of the editor for a given project, relative to the site root. */
export const projectEditorPath = (id: string): string =>
  `/editor?${PROJECT_QUERY_PARAM}=${encodeURIComponent(id)}`;
