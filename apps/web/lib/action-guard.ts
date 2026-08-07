/* Who is calling, and what the interface gets back when it goes wrong.
 *
 * Every server action starts the same way: find the signed-in user (the id is
 * NEVER taken from what the browser sends), and finish the same way: return a
 * result the interface can show instead of throwing. Both halves used to be
 * copied into each actions file; this is the single copy.
 *
 * Not a 'use server' file itself — those may export only async actions, and
 * these are helpers the actions import.
 */

import { auth } from '@/auth';
import { hasDatabase } from '@/db';
import { ForbiddenError, NotFoundError, type Actor } from './projects';
import type { ServerErrorCode } from './server-errors';

/** The signed-in user, or a refusal that says why there is none. */
export async function actor(): Promise<Actor> {
  // Without a database there is no sign-in either — do not make it look like a sign-out.
  if (!hasDatabase()) {
    throw new ForbiddenError('noBackend');
  }
  const session = await auth();
  if (!session?.user?.id || !session.user.email) {
    throw new ForbiddenError('notSignedIn');
  }
  return { userId: session.user.id, email: session.user.email };
}

/** Action result for the interface — an error is displayed, not thrown. */
export type ActionResult<T = void> =
  | { ok: true; data: T }
  | { ok: false; error: ServerErrorCode };

export async function guard<T>(fn: () => Promise<T>): Promise<ActionResult<T>> {
  try {
    return { ok: true, data: await fn() };
  } catch (e) {
    if (e instanceof NotFoundError || e instanceof ForbiddenError) {
      return { ok: false, error: e.code };
    }
    // An unexpected error is not shown to the user — it could leak internals.
    console.error('Unexpected error in a server action:', e);
    return { ok: false, error: 'unexpected' };
  }
}
