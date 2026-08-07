/* Server-Sent Events: a stream that says "this project changed".
 *
 * SSE rather than a websocket because the traffic is one-way and rare — a
 * handful of bytes when someone else writes. It also survives proxies and
 * reconnects on its own, which a socket does not.
 */

import { auth } from '@/auth';
import { hasDatabase } from '@/db';
import { accessTo } from '@/lib/projects';
import { subscribe, type ProjectEvent } from '@/lib/project-events';

/** A comment line every so often, so idle proxies do not close the stream. */
const KEEPALIVE_MS = 25_000;

import type { NextRequest } from 'next/server';

export async function GET(
  _req: NextRequest,
  { params }: { params: Promise<{ id: string }> },
) {
  if (!hasDatabase()) return new Response('stream unavailable', { status: 503 });

  const session = await auth();
  if (!session?.user?.id || !session.user.email) {
    return new Response('unauthorized', { status: 401 });
  }

  const { id } = await params;
  // The same permission check as everywhere else: no access, no stream. A
  // stream would otherwise leak the fact that a project exists and is busy.
  const found = await accessTo(
    { userId: session.user.id, email: session.user.email },
    id,
  );
  if (!found) return new Response('not found', { status: 404 });

  const encoder = new TextEncoder();
  let unsubscribe = () => {};
  let keepalive: ReturnType<typeof setInterval> | undefined;

  const stream = new ReadableStream({
    start(controller) {
      const send = (e: ProjectEvent) => {
        controller.enqueue(encoder.encode(`data: ${JSON.stringify(e)}\n\n`));
      };

      // An opening comment makes the browser treat the connection as live.
      controller.enqueue(encoder.encode(': ok\n\n'));

      unsubscribe = subscribe(id, send);
      keepalive = setInterval(() => {
        try {
          controller.enqueue(encoder.encode(': keepalive\n\n'));
        } catch {
          // The client has gone; cancel() will clean up.
        }
      }, KEEPALIVE_MS);
    },
    cancel() {
      unsubscribe();
      if (keepalive) clearInterval(keepalive);
    },
  });

  return new Response(stream, {
    headers: {
      'content-type': 'text/event-stream; charset=utf-8',
      'cache-control': 'no-cache, no-transform',
      connection: 'keep-alive',
      // Tells nginx and friends not to buffer, which would defeat the point.
      'x-accel-buffering': 'no',
    },
  });
}
