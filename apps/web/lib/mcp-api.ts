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

export const noBackend = () =>
  NextResponse.json({ error: 'The backend is not configured.' }, { status: 503 });

/**
 * A project with geometry is tens of kilobytes; nothing legitimate is close
 * to this. Without a ceiling, one request could park megabytes in the
 * database — route handlers have no built-in body limit, unlike server
 * actions.
 */
export const MAX_BODY_BYTES = 2 * 1024 * 1024;

/**
 * Reads and parses the body, refusing what cannot be honest input.
 * Returns a NextResponse for the caller to pass straight through on failure.
 */
export async function readJsonBody(
  req: Request,
): Promise<{ body: unknown } | { response: NextResponse }> {
  const text = await req.text();
  if (text.length > MAX_BODY_BYTES) {
    return {
      response: NextResponse.json(
        { error: 'The request body is too large.' },
        { status: 413 },
      ),
    };
  }
  try {
    return { body: JSON.parse(text) };
  } catch {
    // Malformed JSON is the caller's mistake, not our failure — 400, not 500.
    return {
      response: NextResponse.json(
        { error: 'The request body is not valid JSON.' },
        { status: 400 },
      ),
    };
  }
}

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
