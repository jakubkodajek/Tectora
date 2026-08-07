'use server';

/* Server actions called from the interface.
 *
 * Each one determines the signed-in user itself — the id is NEVER taken from
 * what the browser sends. Permissions themselves are handled by
 * `lib/projects.ts`.
 */

import { revalidatePath } from 'next/cache';
import { auth } from '@/auth';
import { hasDatabase } from '@/db';
import * as account from './account';
import * as orgs from './organizations';
import * as repo from './projects';
import type { Actor } from './projects';
import type { ServerErrorCode } from './server-errors';

async function actor(): Promise<Actor> {
  // Without a database there is no sign-in either — do not make it look like a sign-out.
  if (!hasDatabase()) {
    throw new repo.ForbiddenError(
'noBackend');
  }
  const session = await auth();
  if (!session?.user?.id || !session.user.email) {
    throw new repo.ForbiddenError('notSignedIn');
  }
  return { userId: session.user.id, email: session.user.email };
}

/** Action result for the interface — an error is displayed, not thrown. */
export type ActionResult<T = void> =
  | { ok: true; data: T }
  | { ok: false; error: ServerErrorCode };

async function guard<T>(fn: () => Promise<T>): Promise<ActionResult<T>> {
  try {
    return { ok: true, data: await fn() };
  } catch (e) {
    if (e instanceof repo.NotFoundError || e instanceof repo.ForbiddenError) {
      return { ok: false, error: e.code };
    }
    // An unexpected error is not shown to the user — it could leak internals.
    console.error('Unexpected error in a server action:', e);
    return { ok: false, error: 'unexpected' };
  }
}

/* ------------------------------------------------------------- projects */

export async function listProjectsAction(scope: repo.ProjectScope = 'all') {
  return guard(async () => repo.listProjects(await actor(), scope));
}

export async function getProjectAction(id: string) {
  return guard(async () => repo.getProject(await actor(), id));
}

/**
 * Creating needs the full input; updating only the fields that changed.
 * The union says exactly that, so a rename cannot accidentally be required to
 * resend the geometry — which would record a pointless version.
 */
export type SaveProjectInput =
  | ({ id: string } & Partial<repo.ProjectInput>)
  | ({ id?: undefined } & repo.ProjectInput);

export async function saveProjectAction(input: SaveProjectInput) {
  return guard(async () => {
    const a = await actor();
    const { id, ...rest } = input;
    const saved = id
      ? await repo.updateProject(a, id, rest)
      : await repo.createProject(a, rest as repo.ProjectInput);
    revalidatePath('/');
    return saved;
  });
}

export async function deleteProjectAction(id: string) {
  return guard(async () => {
    await repo.deleteProject(await actor(), id);
    revalidatePath('/');
  });
}

export async function duplicateProjectAction(id: string) {
  return guard(async () => {
    const copy = await repo.duplicateProject(await actor(), id);
    revalidatePath('/');
    return copy;
  });
}

export async function renameProjectAction(id: string, name: string) {
  return guard(async () => {
    const trimmed = name.trim();
    if (trimmed.length === 0) {
      throw new repo.ForbiddenError('emptyName');
    }
    const p = await repo.updateProject(await actor(), id, { name: trimmed });
    revalidatePath('/');
    return p;
  });
}

/* -------------------------------------------------------------- sharing */

export async function shareProjectAction(
  id: string,
  email: string,
  level: 'view' | 'edit',
) {
  return guard(async () => {
    await repo.shareProject(await actor(), id, email, level);
    revalidatePath(`/editor`);
  });
}

export async function unshareProjectAction(id: string, email: string) {
  return guard(async () => {
    await repo.unshareProject(await actor(), id, email);
    revalidatePath(`/editor`);
  });
}

export async function listSharesAction(id: string) {
  return guard(async () => repo.listShares(await actor(), id));
}

/* -------------------------------------------------------- organizations */

export async function myOrganizationsAction() {
  return guard(async () => orgs.myOrganizations(await actor()));
}

export async function createOrganizationAction(name: string) {
  return guard(async () => {
    const org = await orgs.createOrganization(await actor(), name);
    revalidatePath('/settings');
    return org;
  });
}

export async function listMembersAction(orgId: string) {
  return guard(async () => orgs.listMembers(await actor(), orgId));
}

export async function inviteMemberAction(
  orgId: string,
  email: string,
  role: orgs.Role = 'member',
) {
  return guard(async () => {
    const r = await orgs.inviteMember(await actor(), orgId, email, role);
    revalidatePath('/settings');
    return r;
  });
}

export async function removeMemberAction(orgId: string, userId: string) {
  return guard(async () => {
    await orgs.removeMember(await actor(), orgId, userId);
    revalidatePath('/settings');
  });
}

export async function setRoleAction(
  orgId: string,
  userId: string,
  role: orgs.Role,
) {
  return guard(async () => {
    await orgs.setRole(await actor(), orgId, userId, role);
    revalidatePath('/settings');
  });
}

export async function setEmailDomainAction(orgId: string, domain: string | null) {
  return guard(async () => {
    await orgs.setEmailDomain(await actor(), orgId, domain);
    revalidatePath('/settings');
  });
}

/* --------------------------------------------------------------- account */

export async function exportMyDataAction() {
  return guard(async () => account.exportEverything(await actor()));
}

export async function deleteMyAccountAction() {
  return guard(async () => {
    await account.deleteAccount(await actor());
  });
}
