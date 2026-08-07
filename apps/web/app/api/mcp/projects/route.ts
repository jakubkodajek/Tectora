/* API for the MCP server — listing and saving projects.
 *
 * Authenticated by token, not by a browser session. Permissions themselves
 * are handled by `lib/projects.ts` exactly as they are for a human — the AI
 * gets no shortcuts.
 */

import { NextResponse } from 'next/server';
import { actorFromRequest } from '@/lib/api-tokens';
import {
  createProject,
  ForbiddenError,
  listProjects,
  NotFoundError,
  updateProject,
  type ProjectScope,
} from '@/lib/projects';

const unauthorized = () =>
  NextResponse.json(
    { error: 'Neplatný nebo chybějící token. Vygeneruj si ho v Nastavení.' },
    { status: 401 },
  );

function handle(e: unknown): NextResponse {
  if (e instanceof NotFoundError) {
    return NextResponse.json({ error: e.message }, { status: 404 });
  }
  if (e instanceof ForbiddenError) {
    return NextResponse.json({ error: e.message }, { status: 403 });
  }
  console.error('Chyba v MCP API:', e);
  return NextResponse.json({ error: 'Něco se pokazilo.' }, { status: 500 });
}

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
    return handle(e);
  }
}

export async function POST(req: Request) {
  const actor = await actorFromRequest(req);
  if (!actor) return unauthorized();

  try {
    const body = await req.json();
    if (typeof body?.name !== 'string' || body.name.trim().length === 0) {
      return NextResponse.json(
        { error: 'Chybí název zakázky.' },
        { status: 400 },
      );
    }

    const input = {
      name: body.name,
      note: body.note ?? '',
      locationName: body.locationName ?? null,
      data: body.data,
      result: body.result ?? null,
    };

    const saved = body.id
      ? await updateProject(actor, body.id, input)
      : await createProject(actor, input);

    return NextResponse.json({ id: saved.id, name: saved.name });
  } catch (e) {
    return handle(e);
  }
}
