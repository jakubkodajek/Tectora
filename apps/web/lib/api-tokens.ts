/* Tokens for access over MCP.
 *
 * A token is shown to the user ONCE, at creation. Only a SHA-256 hash stays
 * in the database, so whoever gets to the database still cannot sign in as
 * someone else.
 */

import { and, desc, eq, isNull } from 'drizzle-orm';
import { db } from '@/db';
import { apiTokens, users } from '@/db/schema';
import { ForbiddenError, type Actor } from './projects';

const PREFIX = 'tect_';

async function sha256(text: string): Promise<string> {
  const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('');
}

/**
 * Creates a token. The returned `token` must be copied straight away — nobody
 * will ever see it again.
 */
export async function createToken(actor: Actor, label: string) {
  const trimmed = label.trim();
  if (trimmed.length < 1) {
    throw new ForbiddenError('tokenNeedsLabel');
  }

  const raw = new Uint8Array(32);
  crypto.getRandomValues(raw);
  const token =
    PREFIX + [...raw].map((b) => b.toString(16).padStart(2, '0')).join('');

  const [row] = await db
    .insert(apiTokens)
    .values({
      userId: actor.userId,
      label: trimmed,
      tokenHash: await sha256(token),
      hint: token.slice(-4),
    })
    .returning();

  /*
   * The row goes back to the browser, and the row contains `tokenHash`. The
   * whole point of storing only a hash is that the hash stays in the
   * database; handing it to a React state tree — and from there into every
   * error report and dev-tools snapshot — gives that away for nothing. So the
   * hash is dropped here, by name, rather than the caller being trusted to
   * ignore it.
   */
  const { tokenHash: _secret, userId: _owner, ...record } = row;
  return { token, record };
}

export async function listTokens(actor: Actor) {
  return db
    .select({
      id: apiTokens.id,
      label: apiTokens.label,
      hint: apiTokens.hint,
      lastUsedAt: apiTokens.lastUsedAt,
      revokedAt: apiTokens.revokedAt,
      createdAt: apiTokens.createdAt,
    })
    .from(apiTokens)
    .where(eq(apiTokens.userId, actor.userId))
    .orderBy(desc(apiTokens.createdAt));
}

export async function revokeToken(actor: Actor, id: string) {
  await db
    .update(apiTokens)
    .set({ revokedAt: new Date() })
    .where(and(eq(apiTokens.id, id), eq(apiTokens.userId, actor.userId)));
}

/**
 * Verifies the `Authorization: Bearer …` header and returns who is behind the
 * token. Returns null instead of a telling error — an attacker must not learn
 * whether a token does not exist or was merely revoked.
 */
export async function actorFromRequest(req: Request): Promise<Actor | null> {
  const header = req.headers.get('authorization');
  if (!header?.startsWith('Bearer ')) return null;

  const token = header.slice(7).trim();
  if (!token.startsWith(PREFIX)) return null;

  const [row] = await db
    .select({ id: apiTokens.id, userId: apiTokens.userId, email: users.email })
    .from(apiTokens)
    .innerJoin(users, eq(users.id, apiTokens.userId))
    .where(
      and(eq(apiTokens.tokenHash, await sha256(token)), isNull(apiTokens.revokedAt)),
    );
  if (!row) return null;

  // Last-used is handy when the user wants to tell which token is dead.
  await db
    .update(apiTokens)
    .set({ lastUsedAt: new Date() })
    .where(eq(apiTokens.id, row.id));

  return { userId: row.userId, email: row.email, viaMcp: true };
}
