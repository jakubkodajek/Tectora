/* Tools over the project library. These require a token.
 *
 * Permissions are not handled here — the app checks them with the same code
 * it uses for a human. The server only passes the token and translates the
 * response.
 */

import type { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import {
  EMPTY_BUILDING,
  summariseProject,
  PROJECT_DATA_VERSION,
  projectEditorPath,
  type BuildingData,
  type Dormer,
  type EdgeType,
  type ProjectResult,
  type ProjectTotals,
} from '@tectora/core';
import { api, ApiError } from '../client.ts';
import { BASE_URL, DEFAULT_PAGE_SIZE } from '../constants.ts';
import { cz, fail, mm, reply, table, type ToolResult } from '../format.ts';
import {
  ExportInput,
  ExportOutput,
  GetInput,
  ListInput,
  ListOutput,
  ProjectOutput,
  SaveInput,
  SaveOutput,
} from '../schemas.ts';

/** Shape returned by the web app's API. Its field names are Czech. */
type ApiProject = {
  id: string;
  name: string;
  note?: string;
  location: string | null;
  origin: 'mine' | 'org' | 'shared';
  measures: { roofAreaM2?: number } | null;
  geometry?: unknown;
  updatedAt: string;
};

const ORIGIN: Record<string, string> = {
  mine: 'mine',
  org: 'organization',
  shared: 'shared with me',
};

/** The quantities cached with a project, rounded to the millimetre. */
const toResult = (t: ProjectTotals): ProjectResult => ({
  roofAreaM2: mm(t.roofAreaM2),
  planAreaM2: mm(t.planAreaM2),
  ridgeM: mm(t.ridgeM),
  hipCount: t.hipCount,
  hipM: mm(t.hipM),
  valleyCount: t.valleyCount,
  valleyM: mm(t.valleyM),
  eavesM: mm(t.eavesM),
  rakeM: mm(t.rakeM),
  apexHeightM: mm(t.apexHeightM),
});

/**
 * Turns the tool's arguments into buildings the engine understands, or
 * returns the sentence explaining why it cannot.
 *
 * Two input shapes collapse here: `buildings` for a real drawing, and the
 * flat `footprint` + `pitch_deg` for the common single-roof case. Everything
 * downstream sees only the array.
 */
function toBuildings(args: {
  footprint?: readonly (readonly number[])[];
  pitch_deg?: number;
  edge_types?: readonly string[];
  buildings?: readonly {
    name?: string;
    footprint: readonly (readonly number[])[];
    pitch_deg: number;
    edge_types?: readonly string[];
    edge_pitches_deg?: readonly (number | null)[];
    wall_height_m: number;
    eave_height_m: number;
    dormers?: readonly {
      kind: string;
      face_index: number;
      along_m: number;
      width_m: number;
      depth_m: number;
      pitch_deg: number;
      front_height_m: number;
    }[];
  }[];
}): BuildingData[] | string {
  const source =
    args.buildings ??
    (args.footprint && args.pitch_deg !== undefined
      ? [
          {
            footprint: args.footprint,
            pitch_deg: args.pitch_deg,
            edge_types: args.edge_types,
            wall_height_m: EMPTY_BUILDING.wallHeightM,
            eave_height_m: EMPTY_BUILDING.eaveHeightM,
          },
        ]
      : undefined);

  if (!source) {
    return (
      'Give either buildings, or footprint together with pitch_deg for a ' +
      'single roof.'
    );
  }

  const out: BuildingData[] = [];
  for (const [i, b] of source.entries()) {
    const where = source.length > 1 ? ` (building ${i + 1})` : '';
    const n = b.footprint.length;
    if (b.edge_types && b.edge_types.length !== n) {
      return `The footprint has ${n} points but edge_types has ${b.edge_types.length} entries${where}. Every edge needs its own kind.`;
    }
    const perEdge = 'edge_pitches_deg' in b ? b.edge_pitches_deg : undefined;
    if (perEdge && perEdge.length !== n) {
      return `The footprint has ${n} points but edge_pitches_deg has ${perEdge.length} entries${where}.`;
    }

    out.push({
      ...('name' in b && b.name ? { name: b.name } : {}),
      points: b.footprint.map((p) => [p[0], p[1]] as [number, number]),
      edgeTypes: (b.edge_types ?? b.footprint.map(() => 'eave')) as EdgeType[],
      pitchDeg: b.pitch_deg,
      wallHeightM: b.wall_height_m,
      eaveHeightM: b.eave_height_m,
      ...(perEdge ? { edgePitches: [...perEdge] } : {}),
      ...(('dormers' in b && b.dormers?.length)
        ? {
            dormers: b.dormers.map(
              (d): Dormer => ({
                kind: d.kind as Dormer['kind'],
                faceIndex: d.face_index,
                alongM: d.along_m,
                widthM: d.width_m,
                depthM: d.depth_m,
                pitchDeg: d.pitch_deg,
                frontHeightM: d.front_height_m,
              }),
            ),
          }
        : {}),
    });
  }
  return out;
}

/** Turns a client error into a tool result. Not repeated anywhere else. */
const onError = (e: unknown): ToolResult =>
  e instanceof ApiError
    ? fail(e.message, e.hint)
    : fail(
        `Unexpected error: ${(e as Error).message}`,
        'Try again; if it keeps happening, check the application log.',
      );

export function registerProjectTools(server: McpServer): void {
  server.registerTool(
    'tectora_export_report',
    {
      title: 'Link to the take-off as a file',
      description: `Returns a download link to the bill of quantities for a project.

Five formats:
  - pdf: a one-page sheet with the quantities and a drawing of the plan, meant
    to be handed to the customer rather than worked on
  - svg: the plan drawing on its own, vector, for a site printout
  - xlsx: a working spreadsheet — quantities are numbers and the totals are
    live formulas, so a roofer can price it and add waste on top
  - csv: the same table, semicolon separated, for anything that is not Excel
  - tectora: the project itself, geometry included, so it can be reopened

The link needs the same sign-in as the app; it is not a public URL. Hand it to
the user rather than trying to fetch it.

When to use:
  - "Something I can send the customer" -> format='pdf'
  - "Send it to me in Excel" -> format='xlsx'
  - "Just the drawing" -> format='svg'
  - "I want a backup of it" -> format='tectora'

Requires a token.`,
      inputSchema: ExportInput,
      outputSchema: ExportOutput,
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
      },
    },
    async (args): Promise<ToolResult> => {
      try {
        // The project is fetched first so a bad id fails here, with a proper
        // explanation, rather than as a dead link the user discovers later.
        const p = await api<ApiProject>(`/projects/${encodeURIComponent(args.id)}`);
        const url = `${BASE_URL}/api/projects/${encodeURIComponent(args.id)}/export?format=${args.format}`;
        const data = { id: p.id, name: p.name, format: args.format, url };

        return reply(
          data,
          [
            `# ${p.name}`,
            '',
            `[Stáhnout výkaz (${args.format})](${url})`,
            '',
            'Odkaz vyžaduje přihlášení do Tectory.',
          ].join('\n'),
          args.response_format,
        );
      } catch (e) {
        return onError(e);
      }
    },
  );

  server.registerTool(
    'tectora_list_projects',
    {
      title: 'List projects from the library',
      description: `Lists the projects the user has access to.

Paginated — the default page is ${DEFAULT_PAGE_SIZE} projects. When has_more
comes back true, fetch the next page with offset = next_offset.

Returns id, name, location, origin (mine / organization / shared), the last
computed area and the date of the last change. Not the geometry — for that
use tectora_get_project.

Use when:
  - "What projects do I have in progress?"
  - "Find the project in Brno" → search='Brno'
  - Whenever you need a project id for another tool

Requires a token (Settings → AI access).`,
      inputSchema: ListInput,
      outputSchema: ListOutput,
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
      },
    },
    async (args): Promise<ToolResult> => {
      try {
        /*
         * The search and the page are the server's job. This used to fetch the
         * WHOLE library — every note, every cached result — and throw away all
         * but a page of it, once per page.
         */
        const query = new URLSearchParams({
          scope: args.scope,
          limit: String(args.limit),
          offset: String(args.offset),
          ...(args.search?.trim() ? { search: args.search.trim() } : {}),
        });
        const { total, projects: page } = await api<{
          total: number;
          projects: ApiProject[];
        }>(`/projects?${query.toString()}`);

        const hasMore = args.offset + page.length < total;

        const data = {
          total,
          count: page.length,
          offset: args.offset,
          has_more: hasMore,
          ...(hasMore ? { next_offset: args.offset + page.length } : {}),
          projects: page.map((p) => ({
            id: p.id,
            name: p.name,
            location: p.location,
            origin: p.origin,
            area_m2:
              typeof p.measures?.roofAreaM2 === 'number'
                ? mm(p.measures.roofAreaM2)
                : null,
            updated_at: p.updatedAt,
          })),
        };

        const md =
          data.total === 0
            ? args.search?.trim()
              ? `No project matches "${args.search}".`
              : 'The library is still empty.'
            : [
                `# Projects (${data.count} of ${data.total})`,
                '',
                ...data.projects.map(
                  (p) =>
                    `- **${p.name}** (\`${p.id}\`)` +
                    (p.location ? ` · ${p.location}` : '') +
                    (p.area_m2 !== null ? ` · ${cz(p.area_m2)} m²` : '') +
                    ` · ${ORIGIN[p.origin]}`,
                ),
                ...(hasMore ? ['', `Next page: offset = ${data.next_offset}.`] : []),
              ].join('\n');

        return reply(data, md, args.response_format);
      } catch (e) {
        return onError(e);
      }
    },
  );

  server.registerTool(
    'tectora_get_project',
    {
      title: 'Load a single project',
      description: `Loads a project including its geometry — footprint, edge types and pitch.

Use when:
  - Before changing a project, so you know what is in it
  - "What footprint does the Novák house have?"

Get the id from tectora_list_projects.

Errors:
  - A non-existent and an inaccessible project look identical — deliberately,
    so nobody can guess which ids exist.

Requires a token.`,
      inputSchema: GetInput,
      outputSchema: ProjectOutput,
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
      },
    },
    async (args): Promise<ToolResult> => {
      try {
        const p = await api<ApiProject & { geometry: unknown }>(
          `/projects/${encodeURIComponent(args.id)}`,
        );
        const data = {
          id: p.id,
          name: p.name,
          note: p.note ?? '',
          location: p.location,
          geometry: p.geometry,
          measures: p.measures,
          updated_at: p.updatedAt,
          url: `${BASE_URL}${projectEditorPath(p.id)}`,
        };

        return reply(
          data,
          [
            `# ${p.name}`,
            '',
            `[Open in Tectora](${data.url})`,
            '',
            table([
              ['Identifier', `\`${p.id}\``],
              ['Location', p.location ?? '—'],
              ['Note', data.note || '—'],
              ['Updated', p.updatedAt],
            ]),
            '',
            '## Geometry',
            '```json',
            JSON.stringify(p.geometry, null, 2),
            '```',
          ].join('\n'),
          args.response_format,
        );
      } catch (e) {
        return onError(e);
      }
    },
  );

  server.registerTool(
    'tectora_save_project',
    {
      title: 'Save a project to the library',
      description: `Creates a new project, or overwrites an existing one.

Takes the input two ways:
  - a single roof: footprint + pitch_deg, for the common case
  - the full drawing: buildings[], where each one may carry dormers,
    per-edge pitches, edge types and heights

Use buildings[] as soon as the drawing has more than a plain roof — dormers
and differing pitches saved through the simple form would simply be missing,
and the roofer would find out when the material arrived short. Ask
tectora_dormer_kinds for the dormer keys rather than guessing them.

The geometry is computed BEFORE saving, with the same function the editor
uses, so the figures in the library are the figures on screen. Input the
engine refuses never reaches the library: nothing is saved and the error says
which building and why.

Returns a URL. Hand it to the user — an open page refreshes itself after a
save, and a closed one opens on the result.

Without the id parameter a new project is created. With it, the existing one
is overwritten — CAREFUL, the original geometry is replaced. Fields you leave
out are left alone; the previous state stays in the version history, marked
as a change made by AI.

Use when:
  - "Save it as the Novák house" → without id
  - "Here is the drawing, two wings and three dormers" → buildings[]
  - "Change the pitch to 40 in that project" → first tectora_get_project,
    then save with its id

Requires a token and write permission.`,
      inputSchema: SaveInput,
      outputSchema: SaveOutput,
      annotations: {
        readOnlyHint: false,
        // With an id this overwrites an existing project — that is destructive.
        destructiveHint: true,
        idempotentHint: false,
        openWorldHint: true,
      },
    },
    async (args): Promise<ToolResult> => {
      const buildings = toBuildings(args);
      if (typeof buildings === 'string') {
        return fail(buildings, 'Fix the input and call the tool again.');
      }

      // Measured BEFORE it is stored, with the same function the editor uses,
      // so the figure in the listing is the figure on screen.
      const totals = summariseProject(buildings);
      const broken = totals.failed[0];
      if (broken !== undefined) {
        const outcome = totals.each[broken];
        const why = outcome.ok === false ? outcome.error.message : 'unknown';
        return fail(
          `Nothing was saved: building ${broken + 1} makes no sense — ${why}`,
          'Input the engine refuses deliberately never reaches the library — ' +
            'material gets ordered from these figures.',
        );
      }

      const dormerCount = buildings.reduce(
        (n, b) => n + (b.dormers?.length ?? 0),
        0,
      );

      try {
        const saved = await api<{ id: string; name: string }>('/projects', {
          method: 'POST',
          body: {
            id: args.id,
            name: args.name,
            // Absent means "leave it alone": an update that only changes the
            // pitch must not wipe the note or the location. The web API
            // patches only the fields that arrive.
            note: args.note,
            locationName: args.location,
            // The stored shape is owned by @tectora/core, so the editor, the
            // listing and this tool all agree on it without copying a schema.
            data: { version: PROJECT_DATA_VERSION, buildings },
            result: toResult(totals),
          },
        });

        const url = `${BASE_URL}${projectEditorPath(saved.id)}`;
        const data = {
          id: saved.id,
          name: saved.name,
          url,
          building_count: buildings.length,
          dormer_count: dormerCount,
          roof_area_m2: mm(totals.roofAreaM2),
          plan_area_m2: mm(totals.planAreaM2),
          ridge_m: mm(totals.ridgeM),
          hip_count: totals.hipCount,
          hip_m: mm(totals.hipM),
          valley_count: totals.valleyCount,
          valley_m: mm(totals.valleyM),
          eave_m: mm(totals.eavesM),
          rake_m: mm(totals.rakeM),
          ridge_height_m: mm(totals.apexHeightM),
        };

        return reply(
          data,
          [
            `# ${args.id ? 'Overwritten' : 'Saved'}: ${saved.name}`,
            '',
            `[Open in Tectora](${url})`,
            '',
            table([
              ['Roof area', `${cz(data.roof_area_m2)} m²`],
              ['Ridge', `${cz(data.ridge_m)} m`],
              ['Hips', `${data.hip_count} × / ${cz(data.hip_m)} m`],
              ['Valleys', `${data.valley_count} × / ${cz(data.valley_m)} m`],
              ['Eave', `${cz(data.eave_m)} m`],
              ...(buildings.length > 1
                ? ([['Buildings', String(buildings.length)]] as [string, string][])
                : []),
              ...(dormerCount > 0
                ? ([['Dormers', String(dormerCount)]] as [string, string][])
                : []),
              ...(totals.occludedM2 > 0.005
                ? ([['Shaded', `${cz(mm(totals.occludedM2))} m²`]] as [string, string][])
                : []),
            ]),
            '',
            'A page already open on this project refreshes itself.',
          ].join('\n'),
          args.response_format,
        );
      } catch (e) {
        return onError(e);
      }
    },
  );
}
