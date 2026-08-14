/* API for the MCP server — listing and saving projects.
 *
 * Authenticated by token, not by a browser session. Permissions themselves
 * are handled by `lib/projects.ts` exactly as they are for a human — the AI
 * gets no shortcuts.
 */

import { NextResponse } from 'next/server';
import { hasDatabase } from '@/db';
import { actorFromRequest } from '@/lib/api-tokens';
import { mcpError, noBackend, readJsonBody, unauthorized } from '@/lib/mcp-api';
import {
  countVisible,
  createProject,
  listProjects,
  updateProject,
  type ProjectInput,
  type ProjectScope,
} from '@/lib/projects';

export async function GET(req: Request) {
  if (!hasDatabase()) return noBackend();
  const actor = await actorFromRequest(req);
  if (!actor) return unauthorized();

  try {
    const params = new URL(req.url).searchParams;
    const scope = (params.get('scope') ?? 'all') as ProjectScope;
    const search = params.get('search') ?? undefined;
    const limit = Number(params.get('limit'));
    const offset = Number(params.get('offset'));

    // Counted before paging, so the caller knows whether another page exists
    // without having to fetch one to find out.
    const total = await countVisible(actor, scope, search);
    const rows = await listProjects(actor, scope, {
      search,
      ...(Number.isFinite(limit) && limit > 0 ? { limit } : {}),
      ...(Number.isFinite(offset) && offset > 0 ? { offset } : {}),
    });

    return NextResponse.json({
      total,
      projects: rows.map((p) => ({
        id: p.id,
        name: p.name,
        note: p.note,
        location: p.locationName,
        origin: p.scope,
        measures: p.result,
        updatedAt: p.updatedAt,
      })),
    });
  } catch (e) {
    return mcpError(e);
  }
}

export async function POST(req: Request) {
  if (!hasDatabase()) return noBackend();
  const actor = await actorFromRequest(req);
  if (!actor) return unauthorized();

  const read = await readJsonBody(req);
  if ('response' in read) return read.response;
  // Nothing in the body is trusted: every field is checked for its type
  // before it is used, and anything of the wrong shape is treated as absent.
  const body = (read.body ?? {}) as {
    id?: unknown;
    name?: unknown;
    note?: unknown;
    locationName?: unknown;
    data?: unknown;
    result?: unknown;
  };

  try {
    const name = typeof body.name === 'string' ? body.name.trim() : '';
    if (name.length === 0) {
      return NextResponse.json(
        { error: 'The project name is missing.' },
        { status: 400 },
      );
    }
    const note = typeof body.note === 'string' ? body.note : undefined;
    const locationName =
      typeof body.locationName === 'string' || body.locationName === null
        ? body.locationName
        : undefined;

    if (typeof body.id === 'string' && body.id.length > 0) {
      // An update patches ONLY what the request carries. "Change the pitch"
      // must not wipe the note and the location just because the tool call
      // did not mention them.
      const patch: Partial<ProjectInput> = { name };
      if (note !== undefined) patch.note = note;
      if (locationName !== undefined) {
        patch.locationName = locationName;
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
      name,
      note: note ?? '',
      locationName: locationName ?? null,
      data: body.data,
      result: body.result ?? null,
    });
    return NextResponse.json({ id: saved.id, name: saved.name });
  } catch (e) {
    return mcpError(e);
  }
}
