/* Access to projects — the single place that reads and writes them.
 *
 * PRINCIPLE: permissions are checked HERE, not in a component or an action.
 * No function returns a project the user has no right to, not even if they
 * guessed its id. Who may do what:
 *
 *   personal project — the owner; anyone it was shared with, per level
 *   org project      — every member of the organization; shared people per level
 *
 * Level `view` means read, `edit` means read and write. Only the owner, or an
 * admin or owner of the organization, may delete.
 */

import { and, desc, eq, ilike, inArray, isNull, or, sql } from 'drizzle-orm';
import { db } from '@/db';
import { publish } from '@/lib/project-events';
import {
  memberships,
  projects,
  projectVersions,
  shares,
  type Project,
} from '@/db/schema';
import type { ServerErrorCode } from './server-errors';

export class NotFoundError extends Error {
  readonly code: ServerErrorCode = 'notFound';

  constructor() {
    super('The project does not exist, or you have no access to it.');
  }
}

export class ForbiddenError extends Error {
  readonly code: ServerErrorCode;

  constructor(code: ServerErrorCode = 'forbidden') {
    // The message is for a log, never for a screen — the code is what the
    // interface reads.
    super(code);
    this.code = code;
  }
}

export type Access = 'view' | 'edit' | 'owner';

export type Actor = {
  userId: string;
  email: string;
  /** The change came through MCP from an AI — recorded in the version history. */
  viaMcp?: boolean;
};

/**
 * Organizations the user is a member of.
 *
 * A revoked membership leaves its row behind (see the schema — the
 * email-domain rule would otherwise re-create a deleted one on the next
 * sign-in), so every read of this table has to skip the tombstones. Missing
 * it here would mean someone removed from an organization kept reading its
 * projects.
 */
async function orgIdsOf(userId: string): Promise<string[]> {
  const rows = await db
    .select({ id: memberships.organizationId })
    .from(memberships)
    .where(and(eq(memberships.userId, userId), isNull(memberships.removedAt)));
  return rows.map((r) => r.id);
}

/** What access the user has to a project — or null when none. */
export async function accessTo(
  actor: Actor,
  projectId: string,
): Promise<{ project: Project; access: Access } | null> {
  const [project] = await db
    .select()
    .from(projects)
    .where(and(eq(projects.id, projectId), isNull(projects.deletedAt)));
  if (!project) return null;

  if (project.ownerUserId === actor.userId) return { project, access: 'owner' };

  if (project.organizationId) {
    const [m] = await db
      .select()
      .from(memberships)
      .where(
        and(
          eq(memberships.organizationId, project.organizationId),
          eq(memberships.userId, actor.userId),
          isNull(memberships.removedAt),
        ),
      );
    if (m) {
      return { project, access: m.role === 'member' ? 'edit' : 'owner' };
    }
  }

  const [share] = await db
    .select()
    .from(shares)
    .where(
      and(
        eq(shares.projectId, projectId),
        eq(shares.email, actor.email.toLowerCase()),
      ),
    );
  if (share) return { project, access: share.level };

  return null;
}

async function requireAccess(
  actor: Actor,
  projectId: string,
  need: Access,
): Promise<Project> {
  const found = await accessTo(actor, projectId);
  // A non-existent and an inaccessible project look identical — otherwise it
  // would be possible to guess which ids exist.
  if (!found) throw new NotFoundError();

  const rank: Record<Access, number> = { view: 1, edit: 2, owner: 3 };
  if (rank[found.access] < rank[need]) throw new ForbiddenError();
  return found.project;
}

/* ------------------------------------------------------------- reading */

export type ProjectScope = 'all' | 'mine' | 'org' | 'shared';

/** How many projects a listing returns at most. */
const LISTING_MAX = 500;

export type ListOptions = {
  /** Case-insensitive substring of the name or the location. */
  search?: string;
  /** How many to return. Capped at LISTING_MAX either way. */
  limit?: number;
  offset?: number;
};

/**
 * Projects the user can see.
 *
 * Searching and paging happen in SQL rather than over the whole result,
 * because the MCP server pages through this: it used to fetch the entire
 * library — every note, every cached result — and throw away all but
 * twenty-five rows, once per page.
 */
export async function listProjects(
  actor: Actor,
  scope: ProjectScope = 'all',
  options: ListOptions = {},
): Promise<(Project & { scope: 'mine' | 'org' | 'shared' })[]> {
  const orgIds = await orgIdsOf(actor.userId);
  const sharedRows = await db
    .select({ id: shares.projectId })
    .from(shares)
    .where(eq(shares.email, actor.email.toLowerCase()));
  const sharedIds = sharedRows.map((r) => r.id);

  const conditions = [];
  if (scope === 'all' || scope === 'mine') {
    conditions.push(eq(projects.ownerUserId, actor.userId));
  }
  if ((scope === 'all' || scope === 'org') && orgIds.length > 0) {
    conditions.push(inArray(projects.organizationId, orgIds));
  }
  if ((scope === 'all' || scope === 'shared') && sharedIds.length > 0) {
    conditions.push(inArray(projects.id, sharedIds));
  }
  if (conditions.length === 0) return [];

  /*
   * A ceiling, because a listing with no limit is a listing that gets slower
   * every month. Nobody scrolls a thousand projects; whoever needs more than
   * this needs the search box, not more rows.
   */
  const term = options.search?.trim();
  const match = term
    ? // Escaped, because a name may legitimately contain % or _ and a search
      // for "50 %" should not match everything.
      `%${term.replace(/[\\%_]/g, (c) => `\\${c}`).toLowerCase()}%`
    : null;

  const rows = await db
    .select()
    .from(projects)
    .where(
      and(
        isNull(projects.deletedAt),
        or(...conditions),
        ...(match
          ? [or(ilike(projects.name, match), ilike(projects.locationName, match))]
          : []),
      ),
    )
    .orderBy(desc(projects.updatedAt))
    .limit(Math.min(options.limit ?? LISTING_MAX, LISTING_MAX))
    .offset(Math.max(0, options.offset ?? 0));

  return rows.map((p) => ({
    ...p,
    scope:
      p.ownerUserId === actor.userId
        ? ('mine' as const)
        : p.organizationId
          ? ('org' as const)
          : ('shared' as const),
  }));
}

/** How many projects a listing WOULD return, ignoring limit and offset. */
export async function countVisible(
  actor: Actor,
  scope: ProjectScope = 'all',
  search?: string,
): Promise<number> {
  const rows = await listProjects(actor, scope, { search, limit: LISTING_MAX });
  return rows.length;
}

export async function getProject(actor: Actor, id: string): Promise<Project> {
  return requireAccess(actor, id, 'view');
}

/* ------------------------------------------------------------- writing */

/**
 * Ceilings on free-text fields.
 *
 * Nothing legitimate is anywhere near them — they exist so that one request
 * cannot park megabytes in a column that every listing then drags along.
 * Clamped rather than refused: a roofer pasting a long note should lose its
 * tail, not the save.
 */
const NAME_MAX = 200;
const NOTE_MAX = 10_000;

/*
 * Ceilings on the geometry itself.
 *
 * The MCP tool schema states these, but that schema lives in the MCP server
 * package — a client, not a gate. The web API took `data` verbatim into a
 * jsonb column, bounded only by the request size: about 150,000 coordinate
 * pairs would fit. Nothing rejected them, and the export route then runs the
 * straight skeleton over that footprint on the server, which is quadratic in
 * the reflex vertices. One saved project was enough to make every export of
 * it hang, over and over, on the attacker's own account.
 *
 * So the limits are enforced HERE, in the single place writes go through,
 * where both the MCP route and the browser's server action pass.
 */
const MAX_BUILDINGS = 50;
const MAX_POINTS = 500;
const MAX_DORMERS = 50;

/**
 * Refuses geometry no roofer could have drawn.
 *
 * Deliberately shallow: this is a size check, not a validation of the shape —
 * the engine is what decides whether a footprint makes sense, and it says so
 * in its own words. All this does is make sure the engine is never handed
 * something big enough to hurt.
 */
function checkGeometry(data: unknown): void {
  if (data === null || typeof data !== 'object') return;
  const buildings = (data as { buildings?: unknown }).buildings;
  if (!Array.isArray(buildings)) return;

  if (buildings.length > MAX_BUILDINGS) {
    throw new ForbiddenError('tooManyBuildings');
  }
  for (const b of buildings) {
    if (b === null || typeof b !== 'object') continue;
    const { points, dormers } = b as { points?: unknown; dormers?: unknown };
    if (Array.isArray(points) && points.length > MAX_POINTS) {
      throw new ForbiddenError('footprintTooComplex');
    }
    if (Array.isArray(dormers) && dormers.length > MAX_DORMERS) {
      throw new ForbiddenError('tooManyDormers');
    }
  }
}
const clampName = (v: string): string => v.slice(0, NAME_MAX);
const clampNote = (v: string): string => v.slice(0, NOTE_MAX);

export type ProjectInput = {
  name: string;
  note?: string;
  locationName?: string | null;
  lat?: number | null;
  lon?: number | null;
  data: unknown;
  result?: unknown;
  /** When set, the project belongs to the organization instead of the user. */
  organizationId?: string | null;
};

export async function createProject(
  actor: Actor,
  input: ProjectInput,
): Promise<Project> {
  checkGeometry(input.data);

  if (input.organizationId) {
    // A project cannot be created in someone else's organization.
    const [m] = await db
      .select()
      .from(memberships)
      .where(
        and(
          eq(memberships.organizationId, input.organizationId),
          eq(memberships.userId, actor.userId),
          isNull(memberships.removedAt),
        ),
      );
    if (!m) throw new ForbiddenError('notAMember');
  }

  const [created] = await db
    .insert(projects)
    .values({
      name: clampName(input.name),
      note: clampNote(input.note ?? ''),
      locationName: input.locationName ?? null,
      lat: input.lat ?? null,
      lon: input.lon ?? null,
      data: input.data,
      result: input.result ?? null,
      ownerUserId: input.organizationId ? null : actor.userId,
      organizationId: input.organizationId ?? null,
      createdBy: actor.userId,
      updatedBy: actor.userId,
    })
    .returning();

  await db.insert(projectVersions).values({
    projectId: created.id,
    data: input.data,
    changedBy: actor.userId,
    viaMcp: actor.viaMcp ?? false,
  });

  return created;
}

export async function updateProject(
  actor: Actor,
  id: string,
  patch: Partial<ProjectInput>,
): Promise<Project> {
  await requireAccess(actor, id, 'edit');
  if (patch.data !== undefined) checkGeometry(patch.data);

  const [updated] = await db
    .update(projects)
    .set({
      ...(patch.name !== undefined ? { name: clampName(patch.name) } : {}),
      ...(patch.note !== undefined ? { note: clampNote(patch.note) } : {}),
      ...(patch.locationName !== undefined
        ? { locationName: patch.locationName }
        : {}),
      ...(patch.lat !== undefined ? { lat: patch.lat } : {}),
      ...(patch.lon !== undefined ? { lon: patch.lon } : {}),
      ...(patch.data !== undefined ? { data: patch.data } : {}),
      ...(patch.result !== undefined ? { result: patch.result } : {}),
      updatedBy: actor.userId,
      // The database clock, not the browser's. Inserts take their timestamp
      // from `defaultNow()`, and mixing that with a client-side `new Date()`
      // means two clocks at two precisions — a rename would not reliably lift
      // the project to the top of the listing.
      //
      // `clock_timestamp()` rather than `now()`: the latter is the transaction
      // start time and is identical for every statement in one transaction, so
      // two changes in the same transaction would tie.
      updatedAt: sql`clock_timestamp()`,
    })
    .where(eq(projects.id, id))
    .returning();

  // A version is recorded only when the geometry changes — a rename does not clutter the history.
  if (patch.data !== undefined) {
    await db.insert(projectVersions).values({
      projectId: id,
      data: patch.data,
      changedBy: actor.userId,
      viaMcp: actor.viaMcp ?? false,
    });
  }

  // Any tab with this project open finds out straight away.
  publish({ projectId: id, viaMcp: actor.viaMcp ?? false, at: Date.now() });

  return updated;
}

/** Deletion is soft — a project can be restored until it is purged for good. */
export async function deleteProject(actor: Actor, id: string): Promise<void> {
  await requireAccess(actor, id, 'owner');
  await db
    .update(projects)
    .set({ deletedAt: sql`clock_timestamp()`, updatedBy: actor.userId })
    .where(eq(projects.id, id));
}

export async function duplicateProject(
  actor: Actor,
  id: string,
  /** The interface names the copy — it knows which language the user reads. */
  copyName?: string,
): Promise<Project> {
  const src = await requireAccess(actor, id, 'view');
  return createProject(actor, {
    name: copyName?.trim() || `${src.name} (kopie)`,
    note: src.note,
    locationName: src.locationName,
    lat: src.lat,
    lon: src.lon,
    data: src.data,
    result: src.result,
    organizationId: src.organizationId,
  });
}

/* ------------------------------------------------------------- sharing */

export async function shareProject(
  actor: Actor,
  id: string,
  email: string,
  level: 'view' | 'edit',
): Promise<void> {
  await requireAccess(actor, id, 'owner');
  const normalized = email.trim().toLowerCase();
  if (!normalized.includes('@')) {
    throw new ForbiddenError('invalidEmail');
  }
  await db
    .insert(shares)
    .values({ projectId: id, email: normalized, level, sharedBy: actor.userId })
    .onConflictDoUpdate({
      target: [shares.projectId, shares.email],
      set: { level },
    });
}

export async function unshareProject(
  actor: Actor,
  id: string,
  email: string,
): Promise<void> {
  await requireAccess(actor, id, 'owner');
  await db
    .delete(shares)
    .where(
      and(eq(shares.projectId, id), eq(shares.email, email.trim().toLowerCase())),
    );
}

export async function listShares(actor: Actor, id: string) {
  // Owner, not view: the list is other people's email addresses, and only
  // whoever manages the sharing has any business reading them. A read-only
  // recipient could otherwise harvest every address the project was sent to.
  await requireAccess(actor, id, 'owner');
  return db.select().from(shares).where(eq(shares.projectId, id));
}

/* ------------------------------------------------------------- history */

export async function listVersions(actor: Actor, id: string, limit = 20) {
  await requireAccess(actor, id, 'view');
  return db
    .select()
    .from(projectVersions)
    .where(eq(projectVersions.projectId, id))
    .orderBy(desc(projectVersions.createdAt))
    .limit(limit);
}

/** Project count — used to decide whether to show the empty state. */
export async function countProjects(actor: Actor): Promise<number> {
  const [row] = await db
    .select({ n: sql<number>`count(*)::int` })
    .from(projects)
    .where(and(eq(projects.ownerUserId, actor.userId), isNull(projects.deletedAt)));
  return row?.n ?? 0;
}
