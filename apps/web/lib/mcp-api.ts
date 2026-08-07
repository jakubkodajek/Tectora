/* Shared plumbing for the MCP API routes.
 *
 * The MCP endpoints speak to a machine, not to a roofer, so their errors are
 * English — same rule as engine and library messages. The MCP server client
 * translates status codes into advice for the model; these bodies are for
 * logs and for anyone poking the API by hand.
 */

import { NextResponse } from 'next/server';
import { ForbiddenError, NotFoundError } from '@/lib/projects';

export const unauthorized = () =>
  NextResponse.json(
    { error: 'Invalid or missing token. Generate one in Tectora under Settings → AI access.' },
    { status: 401 },
  );

/** Turns a thrown error into the right status. Used by every MCP route. */
export function mcpError(e: unknown): NextResponse {
  if (e instanceof NotFoundError) {
    return NextResponse.json({ error: e.message }, { status: 404 });
  }
  if (e instanceof ForbiddenError) {
    // The code doubles as the message — this API is read by machines.
    return NextResponse.json({ error: e.code }, { status: 403 });
  }
  console.error('MCP API error:', e);
  return NextResponse.json({ error: 'Something went wrong.' }, { status: 500 });
}
