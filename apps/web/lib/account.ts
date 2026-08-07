/* Account deletion and data export — the two GDPR rights that need code.
 *
 * Both are deliberately blunt. An export that leaves something out and a
 * deletion that leaves something behind are the same kind of failure: the user
 * asked a question about their data and got an incomplete answer.
 */

import { eq, inArray } from 'drizzle-orm';
import { db } from '@/db';
import {
  apiTokens,
  memberships,
  organizations,
  projects,
  projectVersions,
  shares,
  users,
} from '@/db/schema';
import { ForbiddenError, type Actor } from './projects';

/** Everything the system holds about one person, in one object. */
export async function exportEverything(actor: Actor): Promise<unknown> {
  const [user] = await db.select().from(users).where(eq(users.id, actor.userId));

  const mine = await db
    .select()
    .from(projects)
    .where(eq(projects.ownerUserId, actor.userId));

  const ids = mine.map((p) => p.id);
  const versions =
    ids.length > 0
      ? await db.select().from(projectVersions).where(inArray(projectVersions.projectId, ids))
      : [];
  const sharedOut =
    ids.length > 0
      ? await db.select().from(shares).where(inArray(shares.projectId, ids))
      : [];

  const orgs = await db
    .select({
      id: organizations.id,
      name: organizations.name,
      role: memberships.role,
      since: memberships.createdAt,
    })
    .from(memberships)
    .innerJoin(organizations, eq(organizations.id, memberships.organizationId))
    .where(eq(memberships.userId, actor.userId));

  // Deliberately without the token hashes: they are secrets, and a hash in an
  // export is a secret in a downloads folder.
  const tokens = await db
    .select({
      label: apiTokens.label,
      hint: apiTokens.hint,
      createdAt: apiTokens.createdAt,
      lastUsedAt: apiTokens.lastUsedAt,
      revokedAt: apiTokens.revokedAt,
    })
    .from(apiTokens)
    .where(eq(apiTokens.userId, actor.userId));

  const sharedWithMe = await db
    .select()
    .from(shares)
    .where(eq(shares.email, actor.email.toLowerCase()));

  return {
    exportedAt: new Date().toISOString(),
    user: user
      ? { id: user.id, name: user.name, email: user.email, createdAt: user.createdAt }
      : null,
    projects: mine,
    projectVersions: versions,
    organizations: orgs,
    sharedByMe: sharedOut,
    sharedWithMe,
    apiTokens: tokens,
  };
}

export class CannotDeleteError extends ForbiddenError {}

/**
 * Deletes the account and everything belonging to it.
 *
 * Refuses while the user still owns an organization: that organization's
 * projects belong to its members, not to the person leaving, and silently
 * taking them all down would destroy other people's work. Hand it over first.
 */
export async function deleteAccount(actor: Actor): Promise<void> {
  const asOwner = await db
    .select()
    .from(memberships)
    .where(eq(memberships.userId, actor.userId));

  if (asOwner.some((m) => m.role === 'owner')) {
    throw new CannotDeleteError('ownsOrganization');
  }

  // Projects reference the user from `createdBy` with ON DELETE RESTRICT, so
  // they go first; everything else cascades from the user row.
  const mine = await db
    .select({ id: projects.id })
    .from(projects)
    .where(eq(projects.ownerUserId, actor.userId));

  if (mine.length > 0) {
    const ids = mine.map((p) => p.id);
    await db.delete(projectVersions).where(inArray(projectVersions.projectId, ids));
    await db.delete(shares).where(inArray(shares.projectId, ids));
    await db.delete(projects).where(inArray(projects.id, ids));
  }

  await db.delete(shares).where(eq(shares.email, actor.email.toLowerCase()));
  await db.delete(apiTokens).where(eq(apiTokens.userId, actor.userId));
  await db.delete(memberships).where(eq(memberships.userId, actor.userId));
  await db.delete(users).where(eq(users.id, actor.userId));
}
