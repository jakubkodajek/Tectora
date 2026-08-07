/* The path the editor actually takes.
 *
 * The editor never calls the repository directly — it calls a server action,
 * which works out who is signed in and only then reaches the database. This
 * exercises that whole path against a real Postgres, with only the session
 * itself stood in for.
 *
 * What it is really checking is the loop from the roadmap: draw, save, come
 * back, and find the same roof.
 */

import { beforeEach, describe, expect, it, vi } from 'vitest';
import { makeTestDb, makeUser, type TestDb } from './db';

let testDb: TestDb;
let signedInAs: { id: string; email: string } | null = null;

vi.mock('@/db', () => ({
  get db() {
    return testDb;
  },
  hasDatabase: () => true,
}));

// Only the session is faked. Everything below it is the real thing.
vi.mock('@/auth', () => ({
  auth: async () => (signedInAs ? { user: signedInAs } : null),
}));

vi.mock('next/cache', () => ({ revalidatePath: () => {} }));

const actions = await import('@/lib/actions');
const { parseProjectData, firstBuilding, singleBuilding, EMPTY_BUILDING } =
  await import('@tectora/core');

const ROOF = singleBuilding({
  ...EMPTY_BUILDING,
  points: [[0, 0], [12, 0], [12, 8], [0, 8]],
  edgeTypes: ['eave', 'gable', 'eave', 'gable'],
  pitchDeg: 35,
});

beforeEach(async () => {
  testDb = await makeTestDb();
  const u = await makeUser(testDb, 'jakub@tectora.cz');
  signedInAs = { id: u.userId, email: u.email };
});

describe('the editor loop', () => {
  it('draw, save, reopen — the roof is still there', async () => {
    // The editor autosaves without an id, which creates the project.
    const created = await actions.saveProjectAction({
      name: 'Dům Novák',
      locationName: 'Brno',
      data: ROOF,
      result: { roofAreaM2: 117.194 },
    });
    expect(created.ok).toBe(true);
    if (!created.ok) return;

    // Reopening loads it by the id from the URL.
    const opened = await actions.getProjectAction(created.data.id);
    expect(opened.ok).toBe(true);
    if (!opened.ok) return;

    const b = firstBuilding(parseProjectData(opened.data.data));
    expect(b.points).toEqual([[0, 0], [12, 0], [12, 8], [0, 8]]);
    expect(b.edgeTypes).toEqual(['eave', 'gable', 'eave', 'gable']);
    expect(b.pitchDeg).toBe(35);
    expect(opened.data.name).toBe('Dům Novák');
    expect(opened.data.locationName).toBe('Brno');
  });

  it('a second save updates instead of creating a duplicate', async () => {
    const first = await actions.saveProjectAction({ name: 'a', data: ROOF });
    expect(first.ok).toBe(true);
    if (!first.ok) return;

    const steeper = singleBuilding({
      ...firstBuilding(parseProjectData(ROOF)),
      pitchDeg: 45,
    });
    await actions.saveProjectAction({ id: first.data.id, data: steeper });

    const all = await actions.listProjectsAction();
    expect(all.ok && all.data.length).toBe(1);

    const opened = await actions.getProjectAction(first.data.id);
    expect(opened.ok && firstBuilding(parseProjectData(opened.data.data)).pitchDeg).toBe(45);
  });

  it('a rename does not need the geometry resent', async () => {
    const p = await actions.saveProjectAction({ name: 'bez názvu', data: ROOF });
    expect(p.ok).toBe(true);
    if (!p.ok) return;

    const renamed = await actions.renameProjectAction(p.data.id, 'Chata Telč');
    expect(renamed.ok).toBe(true);

    const opened = await actions.getProjectAction(p.data.id);
    expect(opened.ok && opened.data.name).toBe('Chata Telč');
    // The geometry survived a save that never mentioned it.
    expect(
      opened.ok && firstBuilding(parseProjectData(opened.data.data)).points.length,
    ).toBe(4);
  });

  it('an empty name does not overwrite the project with nothing', async () => {
    const p = await actions.saveProjectAction({ name: 'Dům', data: ROOF });
    expect(p.ok).toBe(true);
    if (!p.ok) return;

    const bad = await actions.renameProjectAction(p.data.id, '   ');
    expect(bad.ok).toBe(false);

    const opened = await actions.getProjectAction(p.data.id);
    expect(opened.ok && opened.data.name).toBe('Dům');
  });
});

describe('the card menu', () => {
  it('duplicates', async () => {
    const p = await actions.saveProjectAction({ name: 'Dům', data: ROOF });
    if (!p.ok) return;

    const copy = await actions.duplicateProjectAction(p.data.id);
    expect(copy.ok && copy.data.name).toBe('Dům (kopie)');

    const all = await actions.listProjectsAction();
    expect(all.ok && all.data.length).toBe(2);
  });

  it('deletes', async () => {
    const p = await actions.saveProjectAction({ name: 'Dům', data: ROOF });
    if (!p.ok) return;

    expect((await actions.deleteProjectAction(p.data.id)).ok).toBe(true);
    const all = await actions.listProjectsAction();
    expect(all.ok && all.data.length).toBe(0);
  });
});

describe('signed out', () => {
  it('every action refuses, and says so rather than throwing', async () => {
    signedInAs = null;

    for (const r of [
      await actions.saveProjectAction({ name: 'x', data: ROOF }),
      await actions.listProjectsAction(),
      await actions.getProjectAction('whatever'),
      await actions.deleteProjectAction('whatever'),
      await actions.duplicateProjectAction('whatever'),
      await actions.renameProjectAction('whatever', 'y'),
    ]) {
      expect(r.ok).toBe(false);
      if (!r.ok) expect(r.error).toBe('notSignedIn');
    }
  });

  it('nothing reaches the database', async () => {
    signedInAs = null;
    await actions.saveProjectAction({ name: 'x', data: ROOF });

    const { projects } = await import('@/db/schema');
    expect(await testDb.select().from(projects)).toHaveLength(0);
  });
});

describe('an unexpected failure is not shown to the user', () => {
  it('reports a plain message instead of leaking internals', async () => {
    // A project id of the wrong type makes the database itself complain.
    const r = await actions.getProjectAction('not-a-uuid-at-all');
    expect(r.ok).toBe(false);
    // Whatever the driver said, what comes back is one of our own codes — the
    // interface looks the sentence up, so no database text can reach a screen.
    if (!r.ok) expect(['notFound', 'unexpected']).toContain(r.error);
  });
});
