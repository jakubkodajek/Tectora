/* The two GDPR rights, against a real database.
 *
 * Deletion is the one worth testing hard: it either takes everything or it
 * takes too much. Both failures are bad, and only one of them is reversible.
 */

import { beforeEach, describe, expect, it, vi } from 'vitest';
import { makeTestDb, makeUser, type TestDb } from './db';

let testDb: TestDb;
vi.mock('@/db', () => ({
  get db() {
    return testDb;
  },
  hasDatabase: () => true,
}));

const account = await import('@/lib/account');
const repo = await import('@/lib/projects');
const orgs = await import('@/lib/organizations');
const { apiTokens, memberships, projects, users } = await import('@/db/schema');
const tokens = await import('@/lib/api-tokens');

const ROOF = { version: 1, buildings: [] };

let alice: { userId: string; email: string };
let bob: { userId: string; email: string };

beforeEach(async () => {
  testDb = await makeTestDb();
  alice = await makeUser(testDb, 'alice@firma.cz');
  bob = await makeUser(testDb, 'bob@jinde.cz');
});

describe('exporting my data', () => {
  it('includes the projects, versions and shares', async () => {
    const p = await repo.createProject(alice, { name: 'Dům', data: ROOF });
    await repo.shareProject(alice, p.id, bob.email, 'view');

    const dump = (await account.exportEverything(alice)) as Record<string, unknown[]>;

    expect((dump.projects as { name: string }[])[0].name).toBe('Dům');
    expect(dump.projectVersions).toHaveLength(1);
    expect(dump.sharedByMe).toHaveLength(1);
    expect((dump.user as unknown as { email: string }).email).toBe(alice.email);
  });

  it('includes what others shared with me', async () => {
    const theirs = await repo.createProject(bob, { name: 'Cizí', data: ROOF });
    await repo.shareProject(bob, theirs.id, alice.email, 'edit');

    const dump = (await account.exportEverything(alice)) as Record<string, unknown[]>;
    expect(dump.sharedWithMe).toHaveLength(1);
  });

  it('never contains a token hash', async () => {
    await tokens.createToken(alice, 'Claude');
    const dump = (await account.exportEverything(alice)) as Record<string, unknown>;

    // The label and hint are useful; the hash is a secret and must not travel.
    const json = JSON.stringify(dump);
    expect(json).toContain('Claude');
    expect(json).not.toContain('tokenHash');
    const [row] = await testDb.select().from(apiTokens);
    expect(json).not.toContain(row.tokenHash);
  });

  it('does not leak someone else\'s project', async () => {
    await repo.createProject(bob, { name: 'Bobovo tajemství', data: ROOF });
    const dump = (await account.exportEverything(alice)) as Record<string, unknown>;
    expect(JSON.stringify(dump)).not.toContain('Bobovo tajemství');
  });
});

describe('deleting my account', () => {
  it('takes the projects, tokens and memberships with it', async () => {
    await repo.createProject(alice, { name: 'Dům', data: ROOF });
    await tokens.createToken(alice, 'Claude');

    await account.deleteAccount(alice);

    expect(await testDb.select().from(projects)).toHaveLength(0);
    expect(await testDb.select().from(apiTokens)).toHaveLength(0);
    expect(
      (await testDb.select().from(users)).map((u) => u.email),
      'only the other user is left',
    ).toEqual([bob.email]);
  });

  it('leaves other people\'s projects alone', async () => {
    await repo.createProject(bob, { name: 'Bobův dům', data: ROOF });
    await repo.createProject(alice, { name: 'Alicin dům', data: ROOF });

    await account.deleteAccount(alice);

    const left = await testDb.select().from(projects);
    expect(left.map((p) => p.name)).toEqual(['Bobův dům']);
  });

  it('removes the shares pointing at my address', async () => {
    const theirs = await repo.createProject(bob, { name: 'Cizí', data: ROOF });
    await repo.shareProject(bob, theirs.id, alice.email, 'view');

    await account.deleteAccount(alice);
    // The project survives, but nobody is sharing it with a deleted account.
    expect(await repo.listProjects(bob)).toHaveLength(1);
    const dump = (await account.exportEverything(bob)) as Record<string, unknown[]>;
    expect(dump.sharedByMe).toHaveLength(0);
  });

  it('refuses while I still own an organization', async () => {
    await orgs.createOrganization(alice, 'Krovy s.r.o.');

    await expect(account.deleteAccount(alice)).rejects.toThrow(
      account.CannotDeleteError,
    );
    // Nothing was taken down in the attempt.
    expect((await testDb.select().from(users)).length).toBe(2);
  });

  it('allows it once I am only a member', async () => {
    const org = await orgs.createOrganization(bob, 'Krovy s.r.o.');
    await testDb
      .insert(memberships)
      .values({ organizationId: org.id, userId: alice.userId, role: 'member' });

    await account.deleteAccount(alice);

    const left = await testDb.select().from(memberships);
    expect(left.map((m) => m.userId), 'only the owner remains').toEqual([bob.userId]);
  });
});
