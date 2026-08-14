/* Organizations, members and roles.
 *
 * Roles per SPEC.md O-2:
 *   owner  — everything, including deleting the organization
 *   admin  — managing members and settings
 *   member — working with projects
 */

import { and, eq, isNull } from 'drizzle-orm';
import { db } from '@/db';
import { invitations, memberships, organizations, users } from '@/db/schema';
import { ForbiddenError, NotFoundError, type Actor } from './projects';

export type Role = 'owner' | 'admin' | 'member';

const RANK: Record<Role, number> = { member: 1, admin: 2, owner: 3 };

/**
 * The user's role, or null when they have none.
 *
 * A revoked membership leaves its row behind as a tombstone (see the schema),
 * so every read has to skip it — otherwise removing someone would take their
 * access away everywhere except here.
 */
async function roleOf(userId: string, orgId: string): Promise<Role | null> {
  const [m] = await db
    .select()
    .from(memberships)
    .where(
      and(
        eq(memberships.organizationId, orgId),
        eq(memberships.userId, userId),
        isNull(memberships.removedAt),
      ),
    );
  return m?.role ?? null;
}

async function requireRole(actor: Actor, orgId: string, need: Role): Promise<void> {
  const role = await roleOf(actor.userId, orgId);
  // A non-member never learns the organization exists.
  if (!role) throw new NotFoundError();
  if (RANK[role] < RANK[need]) {
    throw new ForbiddenError(
      need === 'owner'
        ? 'orgOwnerOnly'
        : 'orgAdminOnly',
    );
  }
}

/** Organizations the user belongs to, with their role. */
export async function myOrganizations(actor: Actor) {
  return db
    .select({
      id: organizations.id,
      name: organizations.name,
      emailDomain: organizations.emailDomain,
      role: memberships.role,
    })
    .from(memberships)
    .innerJoin(organizations, eq(organizations.id, memberships.organizationId))
    .where(and(eq(memberships.userId, actor.userId), isNull(memberships.removedAt)));
}

export async function createOrganization(actor: Actor, name: string) {
  const trimmed = name.trim();
  if (trimmed.length < 2) {
    throw new ForbiddenError('orgNameTooShort');
  }
  const [org] = await db.insert(organizations).values({ name: trimmed }).returning();
  // The founder is automatically the owner — otherwise the organization would have no admin.
  await db.insert(memberships).values({
    organizationId: org.id,
    userId: actor.userId,
    role: 'owner',
  });
  return org;
}

export async function listMembers(actor: Actor, orgId: string) {
  await requireRole(actor, orgId, 'member');
  return db
    .select({
      userId: users.id,
      name: users.name,
      email: users.email,
      image: users.image,
      role: memberships.role,
      since: memberships.createdAt,
    })
    .from(memberships)
    .innerJoin(users, eq(users.id, memberships.userId))
    .where(and(eq(memberships.organizationId, orgId), isNull(memberships.removedAt)));
}

export async function inviteMember(
  actor: Actor,
  orgId: string,
  email: string,
  role: Role = 'member',
) {
  await requireRole(actor, orgId, 'admin');
  const normalized = email.trim().toLowerCase();
  if (!normalized.includes('@')) {
    throw new ForbiddenError('invalidEmail');
  }
  if (role === 'owner') {
    throw new ForbiddenError('cannotInviteOwner');
  }

  // Anyone who already has an account joins right away. The rest wait for their first sign-in.
  const [existing] = await db.select().from(users).where(eq(users.email, normalized));
  if (existing) {
    await db
      .insert(memberships)
      .values({ organizationId: orgId, userId: existing.id, role })
      .onConflictDoUpdate({
        target: [memberships.organizationId, memberships.userId],
        // An explicit invitation is a decision to let them back in, so it
        // clears the tombstone the removal left.
        set: { role, removedAt: null },
      });
    return { joined: true as const };
  }

  await db
    .insert(invitations)
    .values({ organizationId: orgId, email: normalized, role, invitedBy: actor.userId })
    .onConflictDoUpdate({
      target: [invitations.organizationId, invitations.email],
      set: { role },
    });
  return { joined: false as const };
}

export async function removeMember(actor: Actor, orgId: string, userId: string) {
  await requireRole(actor, orgId, 'admin');

  const target = await roleOf(userId, orgId);
  if (!target) throw new NotFoundError();
  if (target === 'owner') {
    throw new ForbiddenError('cannotRemoveOwner');
  }
  // An admin may not remove another admin — that takes the owner.
  if (target === 'admin') await requireRole(actor, orgId, 'owner');

  /*
   * Marked, not deleted. The email-domain rule runs on every sign-in, so a
   * deleted row was simply re-created the next morning: the person let go was
   * a member again by breakfast, with edit rights on every project in the
   * organization, and nobody was told. The tombstone is what the rule's
   * `onConflictDoNothing` collides with.
   */
  await db
    .update(memberships)
    .set({ removedAt: new Date() })
    .where(
      and(eq(memberships.organizationId, orgId), eq(memberships.userId, userId)),
    );
}

export async function setRole(
  actor: Actor,
  orgId: string,
  userId: string,
  role: Role,
) {
  await requireRole(actor, orgId, 'owner');
  if (userId === actor.userId) {
    throw new ForbiddenError('cannotChangeOwnRole');
  }
  await db
    .update(memberships)
    .set({ role })
    .where(
      and(eq(memberships.organizationId, orgId), eq(memberships.userId, userId)),
    );
}

/**
 * Domains nobody may claim, because everybody is on them.
 *
 * Claiming `gmail.com` would sweep every Gmail user of the app into one
 * stranger's organization. The list is short on purpose — it covers what a
 * Czech or Slovak roofer actually signs up with, and the ownership check
 * below is what stops the rest.
 */
const PUBLIC_MAIL_DOMAINS = new Set([
  'gmail.com', 'googlemail.com', 'seznam.cz', 'email.cz', 'centrum.cz',
  'centrum.sk', 'post.cz', 'volny.cz', 'atlas.cz', 'azet.sk', 'zoznam.sk',
  'outlook.com', 'hotmail.com', 'live.com', 'icloud.com', 'me.com',
  'yahoo.com', 'proton.me', 'protonmail.com', 'gmx.com', 'mail.com',
]);

/**
 * Automatic assignment by email domain (O-4).
 *
 * This is the most dangerous setting in the application: everyone who signs
 * in on the domain becomes a member, with edit rights on every project in the
 * organization, without an invitation and without being told. So it takes
 * more than the owner's say-so.
 *
 * The shape of the domain was all that used to be checked. Anyone could
 * create an organization with a throwaway address, claim `firma.cz`, and
 * collect that company's staff — names, addresses and all — as they signed
 * in. Three things stand in the way now: the claimant has to be ON the
 * domain, public mail hosts are refused outright, and the unique index means
 * a domain is claimed once rather than fought over.
 */
export async function setEmailDomain(
  actor: Actor,
  orgId: string,
  domain: string | null,
) {
  await requireRole(actor, orgId, 'owner');
  const value = domain?.trim().toLowerCase().replace(/^@/, '') || null;

  if (value) {
    if (!/^[a-z0-9.-]+\.[a-z]{2,}$/.test(value)) {
      throw new ForbiddenError('invalidDomain');
    }
    if (PUBLIC_MAIL_DOMAINS.has(value)) {
      throw new ForbiddenError('publicDomain');
    }
    // Proof of connection: the owner signs in with an address on it. Not a
    // DNS challenge, but it means claiming a domain costs an account there.
    const ownDomain = actor.email.trim().toLowerCase().split('@')[1];
    if (ownDomain !== value) {
      throw new ForbiddenError('notYourDomain');
    }
    const [taken] = await db
      .select({ id: organizations.id })
      .from(organizations)
      .where(eq(organizations.emailDomain, value));
    if (taken && taken.id !== orgId) {
      throw new ForbiddenError('domainTaken');
    }
  }

  await db
    .update(organizations)
    .set({ emailDomain: value })
    .where(eq(organizations.id, orgId));
}

/**
 * Everything that happens to memberships when someone signs in.
 *
 * Called from the Auth.js `signIn` callback — the one place that knows a
 * sign-in happened. The logic lives here, not in `auth.ts`, because a
 * callback buried in the NextAuth config cannot be reached by a test, and
 * this is exactly the code that decides who gets into which organization.
 *
 * Two doors in:
 *   1. a pending invitation for this address (O-3)
 *   2. the organization's email-domain rule (O-4)
 */
export async function onFirstSignIn(userId: string, email: string): Promise<void> {
  const normalized = email.trim().toLowerCase();

  const pending = await db
    .select()
    .from(invitations)
    .where(eq(invitations.email, normalized));

  for (const inv of pending) {
    // An already-accepted invitation must not fire again — the role may have
    // been changed since, and a sign-in must not quietly restore it.
    if (inv.acceptedAt) continue;
    await db
      .insert(memberships)
      .values({ organizationId: inv.organizationId, userId, role: inv.role })
      .onConflictDoNothing();
    await db
      .update(invitations)
      .set({ acceptedAt: new Date() })
      .where(eq(invitations.id, inv.id));
  }

  const domain = normalized.split('@')[1];
  if (!domain) return;

  const matching = await db
    .select()
    .from(organizations)
    .where(eq(organizations.emailDomain, domain));

  for (const org of matching) {
    await db
      .insert(memberships)
      .values({ organizationId: org.id, userId, role: 'member' })
      .onConflictDoNothing();
  }
}
