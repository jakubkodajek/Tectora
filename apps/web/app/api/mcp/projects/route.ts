/* API for the MCP server — listing and saving projects.
 *
 * Authenticated by token, not by a browser session. Permissions themselves
 * are handled by `lib/projects.ts` exactly as they are for a human — the AI
 * gets no shortcuts.
 */

import { NextResponse } from 'next/server';
import { actorFromRequest } from '@/lib/api-tokens';
import { mcpError, unauthorized } from '@/lib/mcp-api';
import {
  createProject,
  listProjects,
  updateProject,
  type ProjectInput,
  type ProjectScope,
} from '@/lib/projects';

export async function GET(req: Request) {
  const actor = await actorFromRequest(req);
  if (!actor) return unauthorized();

  try {
    const scope = (new URL(req.url).searchParams.get('scope') ??
      'all') as ProjectScope;
    const rows = await listProjects(actor, scope);
    return NextResponse.json(
      rows.map((p) => ({
        id: p.id,
        name: p.name,
        note: p.note,
        location: p.locationName,
        origin: p.scope,
        measures: p.result,
        updatedAt: p.updatedAt,
      })),
    );
  } catch (e) {
    return mcpError(e);
  }
}

export async function POST(req: Request) {
  const actor = await actorFromRequest(req);
  if (!actor) return unauthorized();

  try {
    const body = await req.json();
    if (typeof body?.name !== 'string' || body.name.trim().length === 0) {
      return NextResponse.json(
        { error: 'The project name is missing.' },
        { status: 400 },
      );
    }

    if (body.id) {
      // An update patches ONLY what the request carries. "Change the pitch"
      // must not wipe the note and the location just because the tool call
      // did not mention them.
      const patch: Partial<ProjectInput> = { name: body.name };
      if (body.note !== undefined) patch.note = body.note;
      if (body.locationName !== undefined) {
        patch.locationName = body.locationName;
        // The old coordinates described the old location; keeping them would
        // put the sun and the map pin in the wrong town.
        patch.lat = null;
        patch.lon = null;
      }
      if (body.data !== undefined) patch.data = body.data;
      if (body.result !== undefined) patch.result = body.result;

      const saved = await updateProject(actor, body.id, patch);
      return NextResponse.json({ id: saved.id, name: saved.name });
    }

    const saved = await createProject(actor, {
      name: body.name,
      note: body.note ?? '',
      locationName: body.locationName ?? null,
      data: body.data,
      result: body.result ?? null,
    });
    return NextResponse.json({ id: saved.id, name: saved.name });
  } catch (e) {
    return mcpError(e);
  }
}
