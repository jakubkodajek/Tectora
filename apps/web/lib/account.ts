/* Account deletion and data export — the two GDPR rights that need code.
 *
 * Both are deliberately blunt. An export that leaves something out and a
 * deletion that leaves something behind are the same kind of failure: the user
 * asked a question about their data and got an incomplete answer.
 */

import { and, eq, inArray, isNull, or } from 'drizzle-orm';
import { db } from '@/db';
import {
  apiTokens,
  invitations,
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
    // The export is what the person is a member of now, not what they once
    // were: a revoked membership leaves a tombstone row behind.
    .where(and(eq(memberships.userId, actor.userId), isNull(memberships.removedAt)));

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
 * The stand-in author for work that outlives its maker.
 *
 * A member of an organization draws projects that belong to the organization,
 * not to them — so the projects stay when they leave. But `createdBy`,
 * `changedBy` and `sharedBy` still have to point at *someone* (they are
 * NOT NULL with ON DELETE RESTRICT, precisely so history cannot silently
 * lose its authors). This row is that someone: one per database, no email
 * anyone owns, and it can never sign in because sign-in goes through Google.
 */
async function tombstone(): Promise<string> {
  const email = 'deleted-account@tectora.invalid';
  const [existing] = await db.select().from(users).where(eq(users.email, email));
  if (existing) return existing.id;
  const [made] = await db
    .insert(users)
    .values({ email, name: 'Smazaný účet' })
    .returning();
  return made.id;
}

/**
 * Deletes the account and everything belonging to it.
 *
 * Refuses while the user still owns an organization: that organization's
 * projects belong to its members, not to the person leaving, and silently
 * taking them all down would destroy other people's work. Hand it over first.
 *
 * Work the person did *inside* an organization is different — it survives,
 * re-attributed to the tombstone. GDPR takes the person out of the data;
 * it does not entitle them to take the organization's projects with them.
 */
export async function deleteAccount(actor: Actor): Promise<void> {
  const asOwner = await db
    .select()
    .from(memberships)
    // An organization someone was removed from is not theirs to hand over.
    .where(and(eq(memberships.userId, actor.userId), isNull(memberships.removedAt)));

  if (asOwner.some((m) => m.role === 'owner')) {
    throw new CannotDeleteError('ownsOrganization');
  }

  // Personal projects go entirely — they have no other audience.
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

  // Anything still pointing at the person after that belongs to organization
  // projects. Without re-attribution, the final DELETE would trip the
  // RESTRICT constraints and the person could not leave at all; with a
  // cascade instead, the shares they granted would vanish under their
  // colleagues. The tombstone is created lazily — an account that never
  // touched an organization leaves nothing behind, so it gets no stand-in.
  // All four places a departed user can still be written down. Shares and
  // invitations matter even without any authored project: an org admin who
  // only ever shared and invited would otherwise lose those rows to the
  // cascade — and with them, their colleagues' access.
  const references = await Promise.all([
    db
      .select({ id: projects.id })
      .from(projects)
      .where(
        or(eq(projects.createdBy, actor.userId), eq(projects.updatedBy, actor.userId)),
      )
      .limit(1),
    db
      .select({ id: projectVersions.id })
      .from(projectVersions)
      .where(eq(projectVersions.changedBy, actor.userId))
      .limit(1),
    db
      .select({ id: shares.projectId })
      .from(shares)
      .where(eq(shares.sharedBy, actor.userId))
      .limit(1),
    db
      .select({ id: invitations.id })
      .from(invitations)
      .where(eq(invitations.invitedBy, actor.userId))
      .limit(1),
  ]);

  if (references.some((rows) => rows.length > 0)) {
    const anon = await tombstone();
    await db
      .update(projects)
      .set({ createdBy: anon })
      .where(eq(projects.createdBy, actor.userId));
    await db
      .update(projects)
      .set({ updatedBy: anon })
      .where(eq(projects.updatedBy, actor.userId));
    await db
      .update(projectVersions)
      .set({ changedBy: anon })
      .where(eq(projectVersions.changedBy, actor.userId));
    await db
      .update(shares)
      .set({ sharedBy: anon })
      .where(eq(shares.sharedBy, actor.userId));
    await db
      .update(invitations)
      .set({ invitedBy: anon })
      .where(eq(invitations.invitedBy, actor.userId));
  }

  // Invitations *addressed to* the person are their personal data — and a
  // lingering one would silently re-admit them if they ever signed up again.
  await db.delete(invitations).where(eq(invitations.email, actor.email.toLowerCase()));

  await db.delete(shares).where(eq(shares.email, actor.email.toLowerCase()));
  await db.delete(apiTokens).where(eq(apiTokens.userId, actor.userId));
  await db.delete(memberships).where(eq(memberships.userId, actor.userId));
  await db.delete(users).where(eq(users.id, actor.userId));
}
