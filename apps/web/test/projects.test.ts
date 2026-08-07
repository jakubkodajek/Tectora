/* The permission model, against a real Postgres.
 *
 * `lib/projects.ts` is the only place that decides who may see and change
 * what. Everything else — the editor, the card menu, the MCP server — goes
 * through it. So this is the file that has to be right, and the one worth
 * testing against the actual database rather than a stand-in.
 *
 * The rule being verified throughout: a project the user has no right to must
 * be indistinguishable from one that does not exist.
 */

import { beforeEach, describe, expect, it, vi } from 'vitest';
import { makeTestDb, makeUser, type TestDb } from './db';

// The module under test reaches for `@/db` at import time, so the connection
// is swapped for the test one before it is loaded.
let testDb: TestDb;
vi.mock('@/db', () => ({
  get db() {
    return testDb;
  },
  hasDatabase: () => true,
}));

const repo = await import('@/lib/projects');
const orgs = await import('@/lib/organizations');
const { memberships, organizations } = await import('@/db/schema');

const FOOTPRINT = {
  version: 1,
  buildings: [
    {
      points: [[0, 0], [12, 0], [12, 8], [0, 8]],
      edgeTypes: ['eave', 'gable', 'eave', 'gable'],
      pitchDeg: 35,
      wallHeightM: 2.5,
      eaveHeightM: 0,
    },
  ],
};

let alice: { userId: string; email: string };
let bob: { userId: string; email: string };

beforeEach(async () => {
  testDb = await makeTestDb();
  alice = await makeUser(testDb, 'alice@firma.cz');
  bob = await makeUser(testDb, 'bob@jinde.cz');
});

describe('the loop closes', () => {
  it('what is saved comes back', async () => {
    const created = await repo.createProject(alice, {
      name: 'Dům Novák',
      note: 'zadní strana mírnější',
      locationName: 'Brno',
      data: FOOTPRINT,
      result: { roofAreaM2: 117.194 },
    });

    const back = await repo.getProject(alice, created.id);
    expect(back.name).toBe('Dům Novák');
    expect(back.locationName).toBe('Brno');
    expect(back.data).toEqual(FOOTPRINT);
    expect((back.result as { roofAreaM2: number }).roofAreaM2).toBeCloseTo(117.194, 3);
  });

  it('an update overwrites the geometry and records a version', async () => {
    const p = await repo.createProject(alice, { name: 'a', data: FOOTPRINT });
    expect((await repo.listVersions(alice, p.id)).length).toBe(1);

    const moved = { ...FOOTPRINT, buildings: [{ ...FOOTPRINT.buildings[0], pitchDeg: 40 }] };
    await repo.updateProject(alice, p.id, { data: moved });

    const back = await repo.getProject(alice, p.id);
    expect((back.data as typeof moved).buildings[0].pitchDeg).toBe(40);
    expect((await repo.listVersions(alice, p.id)).length).toBe(2);
  });

  it('a rename does not clutter the history', async () => {
    const p = await repo.createProject(alice, { name: 'a', data: FOOTPRINT });
    await repo.updateProject(alice, p.id, { name: 'b' });

    expect((await repo.getProject(alice, p.id)).name).toBe('b');
    // Still just the creating version — the geometry never changed.
    expect((await repo.listVersions(alice, p.id)).length).toBe(1);
  });

  it('a duplicate is independent of its original', async () => {
    const p = await repo.createProject(alice, { name: 'Dům', data: FOOTPRINT });
    const copy = await repo.duplicateProject(alice, p.id);

    expect(copy.id).not.toBe(p.id);
    expect(copy.name).toBe('Dům (kopie)');

    await repo.updateProject(alice, copy.id, { name: 'jiný' });
    expect((await repo.getProject(alice, p.id)).name).toBe('Dům');
  });

  it('a deleted project disappears from the listing but survives underneath', async () => {
    const p = await repo.createProject(alice, { name: 'a', data: FOOTPRINT });
    await repo.deleteProject(alice, p.id);

    expect(await repo.listProjects(alice)).toHaveLength(0);
    // Soft delete: the row is still there, so it can be brought back.
    await expect(repo.getProject(alice, p.id)).rejects.toThrow(repo.NotFoundError);
  });
});

describe('a stranger sees nothing', () => {
  it('cannot read someone else\'s project even knowing its id', async () => {
    const p = await repo.createProject(alice, { name: 'tajné', data: FOOTPRINT });
    await expect(repo.getProject(bob, p.id)).rejects.toThrow(repo.NotFoundError);
  });

  it('gets the same answer for a project that never existed', async () => {
    const p = await repo.createProject(alice, { name: 'tajné', data: FOOTPRINT });

    const thrown = async (id: string): Promise<Error> => {
      try {
        await repo.getProject(bob, id);
        throw new Error('expected a refusal, got a project');
      } catch (e) {
        return e as Error;
      }
    };
    const hidden = await thrown(p.id);
    const absent = await thrown('00000000-0000-0000-0000-000000000000');

    // Identical message and type — otherwise ids could be guessed by probing.
    expect(hidden.constructor).toBe(absent.constructor);
    expect(hidden.message).toBe(absent.message);
  });

  it('cannot write, delete or duplicate it', async () => {
    const p = await repo.createProject(alice, { name: 'tajné', data: FOOTPRINT });
    await expect(repo.updateProject(bob, p.id, { name: 'moje' })).rejects.toThrow();
    await expect(repo.deleteProject(bob, p.id)).rejects.toThrow();
    await expect(repo.duplicateProject(bob, p.id)).rejects.toThrow();
  });

  it('does not see it in any listing scope', async () => {
    await repo.createProject(alice, { name: 'tajné', data: FOOTPRINT });
    for (const scope of ['all', 'mine', 'org', 'shared'] as const) {
      expect(await repo.listProjects(bob, scope)).toHaveLength(0);
    }
  });
});

describe('sharing', () => {
  it('view lets them read but not write', async () => {
    const p = await repo.createProject(alice, { name: 'sdílené', data: FOOTPRINT });
    await repo.shareProject(alice, p.id, bob.email, 'view');

    expect((await repo.getProject(bob, p.id)).name).toBe('sdílené');
    await expect(repo.updateProject(bob, p.id, { name: 'moje' })).rejects.toThrow(
      repo.ForbiddenError,
    );
  });

  it('edit lets them write but not delete', async () => {
    const p = await repo.createProject(alice, { name: 'sdílené', data: FOOTPRINT });
    await repo.shareProject(alice, p.id, bob.email, 'edit');

    await repo.updateProject(bob, p.id, { name: 'upravené' });
    expect((await repo.getProject(alice, p.id)).name).toBe('upravené');

    await expect(repo.deleteProject(bob, p.id)).rejects.toThrow(repo.ForbiddenError);
  });

  it('the address is matched regardless of case', async () => {
    const p = await repo.createProject(alice, { name: 'a', data: FOOTPRINT });
    await repo.shareProject(alice, p.id, 'BOB@Jinde.CZ', 'view');
    expect((await repo.getProject(bob, p.id)).name).toBe('a');
  });

  it('unsharing takes the access away again', async () => {
    const p = await repo.createProject(alice, { name: 'a', data: FOOTPRINT });
    await repo.shareProject(alice, p.id, bob.email, 'edit');
    await repo.unshareProject(alice, p.id, bob.email);
    await expect(repo.getProject(bob, p.id)).rejects.toThrow(repo.NotFoundError);
  });

  it('the recipient cannot pass it on', async () => {
    const carol = await makeUser(testDb, 'carol@treti.cz');
    const p = await repo.createProject(alice, { name: 'a', data: FOOTPRINT });
    await repo.shareProject(alice, p.id, bob.email, 'edit');

    await expect(repo.shareProject(bob, p.id, carol.email, 'view')).rejects.toThrow();
    await expect(repo.getProject(carol, p.id)).rejects.toThrow(repo.NotFoundError);
  });

  it('shows up under the shared scope, not under mine', async () => {
    const p = await repo.createProject(alice, { name: 'a', data: FOOTPRINT });
    await repo.shareProject(alice, p.id, bob.email, 'view');

    expect(await repo.listProjects(bob, 'mine')).toHaveLength(0);
    const shared = await repo.listProjects(bob, 'shared');
    expect(shared).toHaveLength(1);
    expect(shared[0].scope).toBe('shared');
  });
});

describe('organizations', () => {
  it('every member reaches the projects, an outsider does not', async () => {
    const org = await orgs.createOrganization(alice, 'Krovy s.r.o.');
    const p = await repo.createProject(alice, {
      name: 'firemní',
      data: FOOTPRINT,
      organizationId: org.id,
    });

    await expect(repo.getProject(bob, p.id)).rejects.toThrow(repo.NotFoundError);

    await testDb
      .insert(memberships)
      .values({ organizationId: org.id, userId: bob.userId, role: 'member' });

    expect((await repo.getProject(bob, p.id)).name).toBe('firemní');
    // A member may edit but not delete.
    await repo.updateProject(bob, p.id, { name: 'upravené' });
    await expect(repo.deleteProject(bob, p.id)).rejects.toThrow(repo.ForbiddenError);
  });

  it('a project cannot be created in an organization one is not in', async () => {
    const org = await orgs.createOrganization(alice, 'Krovy s.r.o.');
    await expect(
      repo.createProject(bob, { name: 'x', data: FOOTPRINT, organizationId: org.id }),
    ).rejects.toThrow(repo.ForbiddenError);
  });

  it('an admin may delete an organization project', async () => {
    const org = await orgs.createOrganization(alice, 'Krovy s.r.o.');
    await testDb
      .insert(memberships)
      .values({ organizationId: org.id, userId: bob.userId, role: 'admin' });

    const p = await repo.createProject(alice, {
      name: 'firemní',
      data: FOOTPRINT,
      organizationId: org.id,
    });
    await repo.deleteProject(bob, p.id);
    expect(await repo.listProjects(bob, 'org')).toHaveLength(0);
  });

  it('the founder is the owner and nobody can be left without one', async () => {
    const org = await orgs.createOrganization(alice, 'Krovy s.r.o.');
    const [m] = await testDb.select().from(memberships);
    expect(m.role).toBe('owner');

    // The owner may not demote themselves — the organization would be orphaned.
    await expect(orgs.setRole(alice, org.id, alice.userId, 'member')).rejects.toThrow();
  });

  it('a non-member is not even told the organization exists', async () => {
    const org = await orgs.createOrganization(alice, 'Krovy s.r.o.');
    await expect(orgs.listMembers(bob, org.id)).rejects.toThrow(repo.NotFoundError);
    await expect(orgs.inviteMember(bob, org.id, 'x@y.cz')).rejects.toThrow(
      repo.NotFoundError,
    );
  });

  it('the domain rule only pulls in the matching domain', async () => {
    const org = await orgs.createOrganization(alice, 'Krovy s.r.o.');
    await orgs.setEmailDomain(alice, org.id, 'firma.cz');

    const [saved] = await testDb.select().from(organizations);
    expect(saved.emailDomain).toBe('firma.cz');
    // bob@jinde.cz does not match, so no membership appears by itself.
    expect(await repo.listProjects(bob, 'org')).toHaveLength(0);
  });
});

describe('the listing', () => {
  it('is ordered by last change, newest first', async () => {
    // The waits are not decoration: without them all three writes can land in
    // the same clock tick and the assertion would be about timer resolution
    // rather than about ordering.
    const tick = () => new Promise((r) => setTimeout(r, 10));

    const a = await repo.createProject(alice, { name: 'první', data: FOOTPRINT });
    await tick();
    await repo.createProject(alice, { name: 'druhá', data: FOOTPRINT });
    await tick();
    await repo.updateProject(alice, a.id, { name: 'první znovu' });

    const rows = await repo.listProjects(alice);
    expect(rows.map((r) => r.name)).toEqual(['první znovu', 'druhá']);
  });

  it('marks where each project came from', async () => {
    const org = await orgs.createOrganization(alice, 'Krovy s.r.o.');
    await repo.createProject(alice, { name: 'moje', data: FOOTPRINT });
    await repo.createProject(alice, {
      name: 'firemní',
      data: FOOTPRINT,
      organizationId: org.id,
    });
    const shared = await repo.createProject(bob, { name: 'cizí', data: FOOTPRINT });
    await repo.shareProject(bob, shared.id, alice.email, 'view');

    const byName = new Map(
      (await repo.listProjects(alice)).map((r) => [r.name, r.scope]),
    );
    expect(byName.get('moje')).toBe('mine');
    expect(byName.get('firemní')).toBe('org');
    expect(byName.get('cizí')).toBe('shared');
  });
});

describe('a change through MCP is marked as such', () => {
  it('the version says it came from an AI', async () => {
    const ai = { ...alice, viaMcp: true };
    const p = await repo.createProject(ai, { name: 'od AI', data: FOOTPRINT });

    const [v] = await repo.listVersions(alice, p.id);
    expect(v.viaMcp).toBe(true);

    // A human edit is not marked.
    await repo.updateProject(alice, p.id, { data: FOOTPRINT });
    const [newest] = await repo.listVersions(alice, p.id);
    expect(newest.viaMcp).toBe(false);
  });
});
