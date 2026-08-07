/* Organizations, members and roles.
 *
 * Roles per SPEC.md O-2:
 *   owner  — everything, including deleting the organization
 *   admin  — managing members and settings
 *   member — working with projects
 */

import { and, eq } from 'drizzle-orm';
import { db } from '@/db';
import { invitations, memberships, organizations, users } from '@/db/schema';
import { ForbiddenError, NotFoundError, type Actor } from './projects';

export type Role = 'owner' | 'admin' | 'member';

const RANK: Record<Role, number> = { member: 1, admin: 2, owner: 3 };

async function roleOf(userId: string, orgId: string): Promise<Role | null> {
  const [m] = await db
    .select()
    .from(memberships)
    .where(
      and(eq(memberships.organizationId, orgId), eq(memberships.userId, userId)),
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
    .where(eq(memberships.userId, actor.userId));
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
    .where(eq(memberships.organizationId, orgId));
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
        set: { role },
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

  await db
    .delete(memberships)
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
 * Automatic assignment by email domain (O-4).
 * Only the owner may enable it — it grants access to a whole domain at once.
 */
export async function setEmailDomain(
  actor: Actor,
  orgId: string,
  domain: string | null,
) {
  await requireRole(actor, orgId, 'owner');
  const value = domain?.trim().toLowerCase().replace(/^@/, '') || null;
  if (value && !/^[a-z0-9.-]+\.[a-z]{2,}$/.test(value)) {
    throw new ForbiddenError('invalidDomain');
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
