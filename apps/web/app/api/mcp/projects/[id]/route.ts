import { NextResponse } from 'next/server';
import { actorFromRequest } from '@/lib/api-tokens';
import { ForbiddenError, getProject, NotFoundError } from '@/lib/projects';

export async function GET(
  req: Request,
  { params }: { params: Promise<{ id: string }> },
) {
  const actor = await actorFromRequest(req);
  if (!actor) {
    return NextResponse.json(
      { error: 'Neplatný nebo chybějící token.' },
      { status: 401 },
    );
  }

  try {
    const { id } = await params;
    const p = await getProject(actor, id);
    return NextResponse.json({
      id: p.id,
      name: p.name,
      note: p.note,
      location: p.locationName,
      geometry: p.data,
      measures: p.result,
      updatedAt: p.updatedAt,
    });
  } catch (e) {
    if (e instanceof NotFoundError) {
      return NextResponse.json({ error: e.message }, { status: 404 });
    }
    if (e instanceof ForbiddenError) {
      return NextResponse.json({ error: e.message }, { status: 403 });
    }
    console.error('Chyba v MCP API:', e);
    return NextResponse.json({ error: 'Něco se pokazilo.' }, { status: 500 });
  }
}
