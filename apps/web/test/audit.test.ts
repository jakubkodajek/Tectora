import { beforeEach, describe, expect, it, vi } from 'vitest';
import { makeTestDb, makeUser, type TestDb } from './db';

/* What the security audit turned up.
 *
 * Each test here was written against a hole that actually existed, and failed
 * before the fix. They stay so the holes stay closed.
 */

let testDb: TestDb;

vi.mock('@/db', () => ({
  get db() {
    return testDb;
  },
  hasDatabase: () => true,
  getDb: () => testDb,
}));

const schema = await import('@/db/schema');
const repo = await import('@/lib/projects');
const orgs = await import('@/lib/organizations');
const account = await import('@/lib/account');

const ROOF = { version: 1, buildings: [] };

beforeEach(async () => {
  testDb = await makeTestDb();
});

describe('an invitation actually lets the colleague in', () => {
  it('first sign-in applies pending invitations', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy s.r.o.');
    await orgs.inviteMember(owner, org.id, 'novy@firma.cz', 'member');

    // The colleague signs in for the first time — the account appears and the
    // sign-in hook runs. Before the fix nothing called it, so the invitation
    // sat in the table forever and the invitee saw an empty library.
    const invitee = await makeUser(testDb, 'novy@firma.cz');
    await orgs.onFirstSignIn(invitee.userId, invitee.email);

    const mine = await orgs.myOrganizations(invitee);
    expect(mine.map((o) => o.id)).toContain(org.id);
  });

  it('sign-in also applies the email-domain rule', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy s.r.o.');
    await orgs.setEmailDomain(owner, org.id, 'firma.cz');

    const walkIn = await makeUser(testDb, 'kdokoliv@firma.cz');
    await orgs.onFirstSignIn(walkIn.userId, walkIn.email);

    const mine = await orgs.myOrganizations(walkIn);
    expect(mine.map((o) => o.id)).toContain(org.id);
  });

  it('an invitation is applied only once', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy s.r.o.');
    await orgs.inviteMember(owner, org.id, 'novy@firma.cz', 'admin');

    const invitee = await makeUser(testDb, 'novy@firma.cz');
    await orgs.onFirstSignIn(invitee.userId, invitee.email);
    // The role was later reduced; a second sign-in must not restore it.
    await orgs.setRole(owner, org.id, invitee.userId, 'member');
    await orgs.onFirstSignIn(invitee.userId, invitee.email);

    const members = await orgs.listMembers(owner, org.id);
    const me = members.find((m) => m.userId === invitee.userId);
    expect(me?.role).toBe('member');
  });
});

describe('leaving does not tear the organization down', () => {
  it('a member who drew organization projects can still delete their account', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy s.r.o.');
    const member = await makeUser(testDb, 'kresli@firma.cz');
    await orgs.inviteMember(owner, org.id, member.email, 'member');

    // The member draws an org project and edits it — createdBy, updatedBy and
    // changedBy all point at them with ON DELETE RESTRICT. Before the fix the
    // final DELETE of the user row hit the constraint and the whole deletion
    // failed with "unexpected".
    const p = await repo.createProject(member, {
      name: 'Hala',
      data: ROOF,
      organizationId: org.id,
    });
    await repo.updateProject(member, p.id, { data: ROOF });

    await account.deleteAccount(member);

    // The organization keeps its project and its history.
    const kept = await repo.getProject(owner, p.id);
    expect(kept.name).toBe('Hala');
    const versions = await repo.listVersions(owner, p.id);
    expect(versions.length).toBeGreaterThan(0);

    // And the person is gone.
    const rows = await testDb
      .select()
      .from(schema.users)
      .where((await import('drizzle-orm')).eq(schema.users.id, member.userId));
    expect(rows).toHaveLength(0);
  });

  it('shares the leaver granted on organization projects survive', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy s.r.o.');
    const member = await makeUser(testDb, 'kresli@firma.cz');
    await orgs.inviteMember(owner, org.id, member.email, 'member');

    const p = await repo.createProject(member, {
      name: 'Hala',
      data: ROOF,
      organizationId: org.id,
    });
    // Sharing needs owner access; the org owner grants it.
    await repo.shareProject(owner, p.id, 'externista@jinde.cz', 'view');

    // Re-point the bookkeeping and check the share is untouched by the leave.
    await account.deleteAccount(member);
    const shares = await repo.listShares(owner, p.id);
    expect(shares.map((s) => s.email)).toContain('externista@jinde.cz');
  });

  it('deletion erases invitations addressed to the person', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy s.r.o.');
    await orgs.inviteMember(owner, org.id, 'odchazi@jinde.cz', 'member');

    const person = await makeUser(testDb, 'odchazi@jinde.cz');
    await account.deleteAccount(person);

    // The email is personal data; a lingering invitation would also silently
    // re-admit them if they ever signed up again.
    const { eq } = await import('drizzle-orm');
    const left = await testDb
      .select()
      .from(schema.invitations)
      .where(eq(schema.invitations.email, 'odchazi@jinde.cz'));
    expect(left).toHaveLength(0);
  });
});

describe('an update over MCP touches only what it carries', () => {
  it('changing the geometry does not wipe the note and the location', async () => {
    const user = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(user, {
      name: 'Dům',
      note: 'Výměna krytiny',
      locationName: 'Kuřim',
      lat: 49.3,
      lon: 16.5,
      data: ROOF,
    });

    // The same path a real AI takes: a token, the route, a body that only
    // mentions the name and the new geometry. Before the fix the route
    // defaulted note to '' and location to null — "change the pitch" quietly
    // erased whatever the roofer had written.
    const { createToken } = await import('@/lib/api-tokens');
    const { token } = await createToken(user, 'test');
    const { POST } = await import('@/app/api/mcp/projects/route');

    const res = await POST(
      new Request('http://localhost/api/mcp/projects', {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          authorization: `Bearer ${token}`,
        },
        body: JSON.stringify({ id: p.id, name: 'Dům', data: ROOF }),
      }),
    );
    expect(res.status).toBe(200);

    const after = await repo.getProject(user, p.id);
    expect(after.note).toBe('Výměna krytiny');
    expect(after.locationName).toBe('Kuřim');
    expect(after.lat).toBeCloseTo(49.3, 5);
  });

  it('a new location drops the old coordinates', async () => {
    const user = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(user, {
      name: 'Dům',
      locationName: 'Kuřim',
      lat: 49.3,
      lon: 16.5,
      data: ROOF,
    });

    const { createToken } = await import('@/lib/api-tokens');
    const { token } = await createToken(user, 'test');
    const { POST } = await import('@/app/api/mcp/projects/route');

    await POST(
      new Request('http://localhost/api/mcp/projects', {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          authorization: `Bearer ${token}`,
        },
        body: JSON.stringify({ id: p.id, name: 'Dům', locationName: 'Vyškov' }),
      }),
    );

    // The old coordinates described the old town; keeping them under a new one
    // would put the sun and the map pin in the wrong place.
    const after = await repo.getProject(user, p.id);
    expect(after.locationName).toBe('Vyškov');
    expect(after.lat).toBeNull();
    expect(after.lon).toBeNull();
  });
});

describe('the MCP API refuses dishonest input', () => {
  const post = async (token: string, body: string) => {
    const { POST } = await import('@/app/api/mcp/projects/route');
    return POST(
      new Request('http://localhost/api/mcp/projects', {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          authorization: `Bearer ${token}`,
        },
        body,
      }),
    );
  };

  it('malformed JSON is the caller\'s mistake, not our crash', async () => {
    const user = await makeUser(testDb, 'majitel@firma.cz');
    const { createToken } = await import('@/lib/api-tokens');
    const { token } = await createToken(user, 'test');

    const res = await post(token, '{not json');
    expect(res.status).toBe(400);
  });

  it('a body over the ceiling is turned away, not stored', async () => {
    const user = await makeUser(testDb, 'majitel@firma.cz');
    const { createToken } = await import('@/lib/api-tokens');
    const { token } = await createToken(user, 'test');

    const huge = JSON.stringify({ name: 'x', data: 'y'.repeat(3 * 1024 * 1024) });
    const res = await post(token, huge);
    expect(res.status).toBe(413);
  });

  it('a name of the wrong type is missing, not a crash', async () => {
    const user = await makeUser(testDb, 'majitel@firma.cz');
    const { createToken } = await import('@/lib/api-tokens');
    const { token } = await createToken(user, 'test');

    const res = await post(token, JSON.stringify({ name: { nested: true }, data: ROOF }));
    expect(res.status).toBe(400);
  });
});

describe('free text has a ceiling', () => {
  it('a kilometre-long name is cut, and the save survives', async () => {
    const user = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(user, {
      name: 'D'.repeat(50_000),
      note: 'n'.repeat(50_000),
      data: ROOF,
    });
    expect(p.name.length).toBeLessThanOrEqual(200);
    expect(p.note.length).toBeLessThanOrEqual(10_000);

    const renamed = await repo.updateProject(user, p.id, { name: 'x'.repeat(50_000) });
    expect(renamed.name.length).toBeLessThanOrEqual(200);
  });
});

describe('who may see the sharing list', () => {
  it('a read-only recipient cannot harvest the other recipients\' addresses', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(owner, { name: 'Dům', data: ROOF });
    await repo.shareProject(owner, p.id, 'prvni@jinde.cz', 'view');
    await repo.shareProject(owner, p.id, 'druhy@jinde.cz', 'edit');

    const viewer = await makeUser(testDb, 'prvni@jinde.cz');
    // They can read the project…
    await repo.getProject(viewer, p.id);
    // …but the list of everyone else it was shared with is the owner's.
    await expect(repo.listShares(viewer, p.id)).rejects.toThrow();
  });

  it('the owner still sees it', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(owner, { name: 'Dům', data: ROOF });
    await repo.shareProject(owner, p.id, 'prvni@jinde.cz', 'view');
    const list = await repo.listShares(owner, p.id);
    expect(list).toHaveLength(1);
  });
});
