import { NextResponse } from 'next/server';
import { hasDatabase } from '@/db';
import { actorFromRequest } from '@/lib/api-tokens';
import { mcpError, noBackend, unauthorized } from '@/lib/mcp-api';
import { getProject } from '@/lib/projects';

export async function GET(
  req: Request,
  { params }: { params: Promise<{ id: string }> },
) {
  if (!hasDatabase()) return noBackend();
  const actor = await actorFromRequest(req);
  if (!actor) return unauthorized();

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
    return mcpError(e);
  }
}
