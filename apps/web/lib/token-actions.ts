'use server';

import { revalidatePath } from 'next/cache';
import { auth } from '@/auth';
import { hasDatabase } from '@/db';
import { createToken, listTokens, revokeToken } from './api-tokens';
import { ForbiddenError, NotFoundError, type Actor } from './projects';
import type { ServerErrorCode } from './server-errors';

async function actor(): Promise<Actor> {
  // Without a database there is no sign-in either — do not make it look like a sign-out.
  if (!hasDatabase()) {
    throw new ForbiddenError(
'noBackend');
  }
  const session = await auth();
  if (!session?.user?.id || !session.user.email) {
    throw new ForbiddenError('notSignedIn');
  }
  return { userId: session.user.id, email: session.user.email };
}

type Result<T> = { ok: true; data: T } | { ok: false; error: ServerErrorCode };

async function guard<T>(fn: () => Promise<T>): Promise<Result<T>> {
  try {
    return { ok: true, data: await fn() };
  } catch (e) {
    if (e instanceof NotFoundError || e instanceof ForbiddenError) {
      return { ok: false, error: e.code };
    }
    console.error('Token operation failed:', e);
    return { ok: false, error: 'unexpected' };
  }
}

export async function createTokenAction(label: string) {
  return guard(async () => {
    const r = await createToken(await actor(), label);
    revalidatePath('/settings');
    return r;
  });
}

export async function listTokensAction() {
  return guard(async () => listTokens(await actor()));
}

export async function revokeTokenAction(id: string) {
  return guard(async () => {
    await revokeToken(await actor(), id);
    revalidatePath('/settings');
  });
}
