/* Calculation tools.
 *
 * They run directly on `@tectora/core`, so they need neither network nor an
 * account. All of them are read-only and idempotent — the same input always
 * yields the same number.
 */

import type { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import {
  calculate,
  calculateDesign,
  DORMER_KINDS,
  measureRoof,
  type EdgeType,
} from '@tectora/core';
import { cz, fail, mm, reply, table, type ToolResult } from '../format.ts';
import {
  DesignInput,
  DesignOutput,
  DormerKindsOutput,
  FootprintInput,
  NoInput,
  RoofOutput,
  TemplateInput,
} from '../schemas.ts';

/** Annotations shared by every calculation: changes nothing, reaches nowhere. */
const PURE = {
  readOnlyHint: true,
  destructiveHint: false,
  idempotentHint: true,
  openWorldHint: false,
} as const;

type Measures = {
  totalAreaM2: number;
  planAreaM2: number;
  ridgeLengthM: number;
  hipLengthM: number;
  hipCount: number;
  valleyLengthM: number;
  valleyCount: number;
  eavesPerimeterM: number;
  rakeLengthM: number;
  apexHeightM: number;
};

/** Quantities in a single shape — shared by both calculation tools. */
function measures(m: Measures) {
  return {
    roof_area_m2: mm(m.totalAreaM2),
    plan_area_m2: mm(m.planAreaM2),
    ridge_m: mm(m.ridgeLengthM),
    hip_count: m.hipCount,
    hip_m: mm(m.hipLengthM),
    valley_count: m.valleyCount,
    valley_m: mm(m.valleyLengthM),
    eave_m: mm(m.eavesPerimeterM),
    rake_m: mm(m.rakeLengthM),
    ridge_height_m: mm(m.apexHeightM),
  };
}

function roofMarkdown(
  heading: string,
  d: ReturnType<typeof measures>,
  faces: { label: string; area_m2: number; pitch_deg: number }[],
): string {
  return [
    `# ${heading}`,
    '',
    table([
      ['Roof area', `${cz(d.roof_area_m2)} m²`],
      ['Plan area', `${cz(d.plan_area_m2)} m²`],
      ['Ridge', `${cz(d.ridge_m)} m`],
      ['Hips', `${d.hip_count} × / ${cz(d.hip_m)} m`],
      ['Valleys', `${d.valley_count} × / ${cz(d.valley_m)} m`],
      ['Eave', `${cz(d.eave_m)} m`],
      ['Rakes', `${cz(d.rake_m)} m`],
      ['Ridge height', `${cz(d.ridge_height_m)} m`],
    ]),
    '',
    `## Faces (${faces.length})`,
    ...faces.map(
      (f) => `- ${f.label}: ${cz(f.area_m2)} m² @ ${cz(f.pitch_deg, 0)}°`,
    ),
  ].join('\n');
}

export function registerCalculationTools(server: McpServer): void {
  server.registerTool(
    'tectora_calculate_from_template',
    {
      title: 'Quantities from a roof template',
      description: `Computes roof quantities from a basic shape and three dimensions.

The fastest route when you know the roof type and the building dimensions.
Uses exact closed-form formulas, not a geometric simulation.

Returns roof area, ridge, hip, valley, eave and rake lengths, ridge height
and a breakdown of the individual faces.

Use when:
  - "A gable roof 12 by 8 metres at 35 degrees" → template='gable'
  - "Hip roof on a 14 by 9 house, pitch 30" → template='hip'
  - "A shed roof on the garage" → template='shed'

Do NOT use when:
  - The footprint is not a rectangle (L, T, U, courtyard) → tectora_calculate_from_footprint
  - There are several buildings occluding each other → tectora_calculate_project

Errors:
  - A pitch outside 1–89° or a non-positive dimension is refused with an explanation.`,
      inputSchema: TemplateInput,
      outputSchema: RoofOutput,
      annotations: PURE,
    },
    async (args): Promise<ToolResult> => {
      try {
        const r = calculate({
          type: args.template,
          lengthM: args.length_m,
          widthM: args.width_m,
          pitchDeg: args.pitch_deg,
          pitchBackDeg: args.back_pitch_deg ?? null,
          eaveOverhangM: args.eave_overhang_m ?? 0,
        });

        const faces = r.faces.map((f) => ({
          label: f.id,
          area_m2: mm(f.areaM2),
          pitch_deg: f.slopeDeg,
        }));
        const data = {
          ...measures({
            ...r,
            planAreaM2: args.length_m * args.width_m,
            // A template reports rakes separately per side.
            rakeLengthM: r.rakeLeftM + r.rakeRightM,
          }),
          faces,
        };

        return reply(
          data,
          roofMarkdown(
            `${args.template} ${cz(args.length_m, 1)} × ${cz(args.width_m, 1)} m @ ${args.pitch_deg}°`,
            data,
            faces,
          ),
          args.response_format,
        );
      } catch (e) {
        return fail(
          `Could not compute: ${(e as Error).message}`,
          'Check that the dimensions are positive and the pitch is between 1° and 89°.',
        );
      }
    },
  );

  server.registerTool(
    'tectora_calculate_from_footprint',
    {
      title: 'Quantities from a drawn footprint',
      description: `Computes quantities from any simple footprint.

Handles L, T, U and cross shapes, inner courtyards, gables, and a pitch set
per individual edge. The kind of every edge (ridge, hip, valley) is derived
from the geometry, not given as input.

When the input makes no geometric sense it returns an error and NOT a wrong
number — material gets ordered from these figures.

Use when:
  - "An L-shaped house, wings 12 by 6 and 6 by 5" → a six-point footprint
  - "A gable roof on a rectangle" → edge_types with 'gable' on the short sides
  - "A building with an inner courtyard" → holes
  - "The front slope shallower than the back" → edge_pitches_deg

Do NOT use when:
  - A plain rectangle with no special features → tectora_calculate_from_template is faster
  - Several buildings stacked → tectora_calculate_project

Errors:
  - "The outline intersects itself" — the points are not in perimeter order
  - "The number of edge types does not match" — edge_types must have as many
    entries as footprint`,
      inputSchema: FootprintInput,
      outputSchema: RoofOutput,
      annotations: PURE,
    },
    async (args): Promise<ToolResult> => {
      if (args.edge_types && args.edge_types.length !== args.footprint.length) {
        return fail(
          `The footprint has ${args.footprint.length} points but edge_types has ${args.edge_types.length} entries.`,
          'Every edge needs its own kind — the arrays must be the same length.',
        );
      }
      if (
        args.edge_pitches_deg &&
        args.edge_pitches_deg.length !== args.footprint.length
      ) {
        return fail(
          `The footprint has ${args.footprint.length} points but edge_pitches_deg has ${args.edge_pitches_deg.length} entries.`,
          'The pitch is given per edge — the arrays must be the same length.',
        );
      }

      try {
        const m = measureRoof(
          args.footprint as [number, number][],
          args.pitch_deg,
          args.edge_types as EdgeType[] | undefined,
          args.holes as [number, number][][] | undefined,
          args.edge_pitches_deg?.map((p) => ({ pitchDeg: p })),
        );

        const faces = m.faces.map((f) => ({
          label: `face over edge ${f.edgeIndex}`,
          area_m2: mm(f.areaM2),
          pitch_deg: f.pitchDeg,
        }));
        const data = { ...measures(m), faces };

        return reply(
          data,
          roofMarkdown(`Footprint of ${args.footprint.length} points`, data, faces),
          args.response_format,
        );
      } catch (e) {
        return fail(
          `Could not compute: ${(e as Error).message}`,
          'Check that the outline does not intersect itself and that the points ' +
            'are in perimeter order (counter-clockwise).',
        );
      }
    },
  );

  server.registerTool(
    'tectora_calculate_project',
    {
      title: 'A project of several buildings, including occlusion',
      description: `Computes a project where several buildings stand beside or above each other.

When one roof stands above another — a tower, a storey above the garage, a
taller extension — the area beneath the taller one is counted only ONCE. The
lower roof is not physically there, it ends against the taller one's wall.

Eave height decides: a building is occluded by every building with a higher
eave. Equal heights do not occlude each other.

Returns the total area, what you would get ignoring occlusion, the difference
between the two, and a per-building breakdown.

Use when:
  - "A house with a garage and a lean-to"
  - "A hall with a taller office section"
  - Whenever a project has more than one building — even if they do not overlap

Errors:
  - An invalid footprint on any building is refused along with its name.`,
      inputSchema: DesignInput,
      outputSchema: DesignOutput,
      annotations: PURE,
    },
    async (args): Promise<ToolResult> => {
      try {
        const d = calculateDesign(
          args.buildings.map((b) => ({
            name: b.name,
            footprint: b.footprint as [number, number][],
            pitchDeg: b.pitch_deg,
            eaveHeightM: b.eave_height_m,
          })),
        );

        const data = {
          total_area_m2: mm(d.totalAreaM2),
          gross_area_m2: mm(d.grossAreaM2),
          occluded_area_m2: mm(d.occludedAreaM2),
          buildings: d.buildings.map((b) => ({
            name: b.name,
            area_m2: mm(b.netAreaM2),
            occluded_m2: mm(b.occludedAreaM2),
            ridge_height_m: mm(b.ridgeHeightM),
          })),
        };

        return reply(
          data,
          [
            `# Project of ${data.buildings.length} buildings`,
            '',
            table([
              ['Total area', `${cz(data.total_area_m2)} m²`],
              ['Ignoring occlusion', `${cz(data.gross_area_m2)} m²`],
              ['Occluded', `${cz(data.occluded_area_m2)} m²`],
            ]),
            '',
            '## Buildings',
            ...data.buildings.map(
              (b) =>
                `- **${b.name}**: ${cz(b.area_m2)} m²` +
                (b.occluded_m2 > 0 ? ` (occluded ${cz(b.occluded_m2)} m²)` : '') +
                `, ridge ${cz(b.ridge_height_m)} m`,
            ),
          ].join('\n'),
          args.response_format,
        );
      } catch (e) {
        return fail(
          `Could not compute: ${(e as Error).message}`,
          'Check the footprints of the individual buildings and their eave heights.',
        );
      }
    },
  );

  server.registerTool(
    'tectora_dormer_kinds',
    {
      title: 'Supported dormer kinds',
      description: `Lists the dormer kinds the engine can compute.

Returns stable keys such as 'shed', 'gable', 'hip', 'half_hip' and
'triangular'. These keys are what other tools expect.

Use when:
  - The user talks about a dormer and you need the right key
  - "Which dormers can you compute?"
  - Before specifying a dormer, so the naming is not guessed

Needs no parameters and no token. The list does not change at runtime, so
calling it once and remembering the answer is enough.`,
      inputSchema: NoInput,
      outputSchema: DormerKindsOutput,
      annotations: PURE,
    },
    async (args): Promise<ToolResult> => {
      const kinds = [...DORMER_KINDS];
      return reply(
        { kinds },
        ['# Dormer kinds', '', ...kinds.map((k) => `- \`${k}\``)].join('\n'),
        args.response_format,
      );
    },
  );
}
