/* Tools over the project library. These require a token.
 *
 * Permissions are not handled here — the app checks them with the same code
 * it uses for a human. The server only passes the token and translates the
 * response.
 */

import type { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import {
  EMPTY_BUILDING,
  measureRoof,
  singleBuilding,
  type EdgeType,
  type ProjectResult,
  type RoofMeasures,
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

/** The quantities cached with a project, in the shape the engine defines. */
const toProjectResult = (m: RoofMeasures): ProjectResult => ({
  roofAreaM2: mm(m.totalAreaM2),
  planAreaM2: mm(m.planAreaM2),
  ridgeM: mm(m.ridgeLengthM),
  hipCount: m.hipCount,
  hipM: mm(m.hipLengthM),
  valleyCount: m.valleyCount,
  valleyM: mm(m.valleyLengthM),
  eavesM: mm(m.eavesPerimeterM),
  rakeM: mm(m.rakeLengthM),
  apexHeightM: mm(m.apexHeightM),
});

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
        const all = await api<ApiProject[]>(`/projects?scope=${args.scope}`);

        const q = args.search?.trim().toLocaleLowerCase('cs');
        const filtered = q
          ? all.filter(
              (p) =>
                p.name.toLocaleLowerCase('cs').includes(q) ||
                (p.location ?? '').toLocaleLowerCase('cs').includes(q),
            )
          : all;

        const page = filtered.slice(args.offset, args.offset + args.limit);
        const hasMore = args.offset + page.length < filtered.length;

        const data = {
          total: filtered.length,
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
            ? q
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
        };

        return reply(
          data,
          [
            `# ${p.name}`,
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

The geometry is computed BEFORE saving. Input the engine refuses never
reaches the library and the tool returns an error instead.

An open page in the browser refreshes itself after a save, so the user can
check the result straight away.

Without the id parameter a new project is created. With it, the existing one
is overwritten — CAREFUL, the original geometry is replaced. The previous
state stays in the version history, marked as a change made by AI.

Use when:
  - "Save it as the Novák house" → without id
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
      if (args.edge_types && args.edge_types.length !== args.footprint.length) {
        return fail(
          `The footprint has ${args.footprint.length} points but edge_types has ${args.edge_types.length} entries.`,
          'Every edge needs its own kind — the arrays must be the same length.',
        );
      }

      let m: ReturnType<typeof measureRoof>;
      try {
        m = measureRoof(
          args.footprint as [number, number][],
          args.pitch_deg,
          args.edge_types as EdgeType[] | undefined,
        );
      } catch (e) {
        return fail(
          `The project was not saved, because the geometry makes no sense: ${(e as Error).message}`,
          'Input the engine refuses deliberately never reaches the library — ' +
            'material gets ordered from these figures.',
        );
      }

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
            data: singleBuilding({
              ...EMPTY_BUILDING,
              points: args.footprint as [number, number][],
              edgeTypes: (args.edge_types ??
                args.footprint.map(() => 'eave')) as EdgeType[],
              pitchDeg: args.pitch_deg,
            }),
            result: toProjectResult(m),
          },
        });

        const data = {
          id: saved.id,
          name: saved.name,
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

        return reply(
          data,
          [
            `# ${args.id ? 'Overwritten' : 'Saved'}: ${saved.name}`,
            '',
            `Identifier: \`${saved.id}\``,
            '',
            table([
              ['Roof area', `${cz(data.roof_area_m2)} m²`],
              ['Ridge', `${cz(data.ridge_m)} m`],
              ['Hips', `${data.hip_count} × / ${cz(data.hip_m)} m`],
              ['Valleys', `${data.valley_count} × / ${cz(data.valley_m)} m`],
              ['Eave', `${cz(data.eave_m)} m`],
            ]),
          ].join('\n'),
          args.response_format,
        );
      } catch (e) {
        return onError(e);
      }
    },
  );
}
