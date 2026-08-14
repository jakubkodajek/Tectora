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

describe('claiming an email domain', () => {
  /*
   * The most dangerous setting in the app: everyone signing in on the domain
   * becomes a member, with edit rights on every project, uninvited and
   * untold. Only the shape of the domain used to be checked — so anyone
   * could sign up with a throwaway address, claim `firma.cz`, and collect
   * that company's staff, names and addresses included, as they signed in.
   */
  it('cannot be a domain the claimant has no address on', async () => {
    const outsider = await makeUser(testDb, 'mallory@gmail.com');
    const org = await orgs.createOrganization(outsider, 'Krovy');

    await expect(orgs.setEmailDomain(outsider, org.id, 'firma.cz')).rejects.toThrow();
  });

  it('cannot be a public mail host, even by someone who uses it', async () => {
    // Otherwise one stranger absorbs every Gmail user of the application.
    const anyone = await makeUser(testDb, 'kdokoliv@gmail.com');
    const org = await orgs.createOrganization(anyone, 'Krovy');

    await expect(orgs.setEmailDomain(anyone, org.id, 'gmail.com')).rejects.toThrow();
  });

  it('is allowed for the domain the owner actually signs in on', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy');

    await orgs.setEmailDomain(owner, org.id, 'firma.cz');
    const mine = await orgs.myOrganizations(owner);
    expect(mine.find((o) => o.id === org.id)?.emailDomain).toBe('firma.cz');
  });

  it('cannot be taken from an organization that already holds it', async () => {
    const first = await makeUser(testDb, 'prvni@firma.cz');
    const orgA = await orgs.createOrganization(first, 'Krovy');
    await orgs.setEmailDomain(first, orgA.id, 'firma.cz');

    const second = await makeUser(testDb, 'druhy@firma.cz');
    const orgB = await orgs.createOrganization(second, 'Jiná firma');
    await expect(orgs.setEmailDomain(second, orgB.id, 'firma.cz')).rejects.toThrow();
  });
});

describe('removing a member sticks', () => {
  it('the domain rule does not re-admit them the next morning', async () => {
    /*
     * The rule runs on every sign-in, and the membership row was deleted — so
     * the person let go was a member again by breakfast, with edit rights on
     * every project in the organization, and nobody was told.
     */
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy');
    await orgs.setEmailDomain(owner, org.id, 'firma.cz');

    const leaver = await makeUser(testDb, 'kolega@firma.cz');
    await orgs.onFirstSignIn(leaver.userId, leaver.email);
    expect((await orgs.myOrganizations(leaver)).map((o) => o.id)).toContain(org.id);

    await orgs.removeMember(owner, org.id, leaver.userId);
    expect(await orgs.myOrganizations(leaver)).toHaveLength(0);

    // Next morning.
    await orgs.onFirstSignIn(leaver.userId, leaver.email);
    expect(await orgs.myOrganizations(leaver)).toHaveLength(0);
  });

  it('and takes the organization\'s projects with it', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy');
    await orgs.setEmailDomain(owner, org.id, 'firma.cz');
    const leaver = await makeUser(testDb, 'kolega@firma.cz');
    await orgs.onFirstSignIn(leaver.userId, leaver.email);

    const p = await repo.createProject(owner, {
      name: 'Hala',
      data: ROOF,
      organizationId: org.id,
    });
    await repo.getProject(leaver, p.id); // a member can read it

    await orgs.removeMember(owner, org.id, leaver.userId);
    await orgs.onFirstSignIn(leaver.userId, leaver.email);

    await expect(repo.getProject(leaver, p.id)).rejects.toThrow();
    expect(await repo.listProjects(leaver, 'all')).toHaveLength(0);
  });

  it('an explicit invitation lets them back in', async () => {
    // Being removed is not a permanent ban — the tombstone is cleared by a
    // deliberate decision, just not by a sign-in.
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy');
    const member = await makeUser(testDb, 'kolega@firma.cz');
    await orgs.inviteMember(owner, org.id, member.email, 'member');
    await orgs.onFirstSignIn(member.userId, member.email);

    await orgs.removeMember(owner, org.id, member.userId);
    expect(await orgs.myOrganizations(member)).toHaveLength(0);

    await orgs.inviteMember(owner, org.id, member.email, 'member');
    expect((await orgs.myOrganizations(member)).map((o) => o.id)).toContain(org.id);
  });

  it('a removed member is off the member list', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy');
    const member = await makeUser(testDb, 'kolega@firma.cz');
    await orgs.inviteMember(owner, org.id, member.email, 'member');
    await orgs.onFirstSignIn(member.userId, member.email);

    await orgs.removeMember(owner, org.id, member.userId);
    const members = await orgs.listMembers(owner, org.id);
    expect(members.map((m) => m.email)).not.toContain('kolega@firma.cz');
  });
});

describe('geometry that would hurt the server', () => {
  /*
   * The MCP schema caps a footprint at 500 points, but that schema lives in
   * the MCP package — a client, not a gate. The web API took `data` verbatim
   * into jsonb: roughly 150,000 coordinate pairs fitted inside the body
   * limit, and the export route then runs the straight skeleton over that
   * footprint on the server, which is quadratic in the reflex vertices. One
   * saved project made every export of it hang.
   */
  const many = (n: number) =>
    Array.from({ length: n }, (_, i) => [Math.cos(i) * 50, Math.sin(i) * 50]);

  it('a footprint with too many points is refused at the write', async () => {
    const user = await makeUser(testDb, 'majitel@firma.cz');
    await expect(
      repo.createProject(user, {
        name: 'Útok',
        data: { version: 1, buildings: [{ points: many(5000), edgeTypes: [] }] },
      }),
    ).rejects.toThrow();
  });

  it('so is a project with an absurd number of buildings', async () => {
    const user = await makeUser(testDb, 'majitel@firma.cz');
    await expect(
      repo.createProject(user, {
        name: 'Útok',
        data: {
          version: 1,
          buildings: Array.from({ length: 200 }, () => ({ points: [], edgeTypes: [] })),
        },
      }),
    ).rejects.toThrow();
  });

  it('and an update cannot smuggle one in either', async () => {
    const user = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(user, { name: 'Dům', data: ROOF });
    await expect(
      repo.updateProject(user, p.id, {
        data: { version: 1, buildings: [{ points: many(5000), edgeTypes: [] }] },
      }),
    ).rejects.toThrow();
  });

  it('an ordinary roof passes without complaint', async () => {
    const user = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(user, {
      name: 'Dům',
      data: { version: 1, buildings: [{ points: many(60), edgeTypes: [] }] },
    });
    expect(p.id).toBeTruthy();
  });
});

describe('the edges of who may do what', () => {
  /*
   * The rules are simple to state and easy to get wrong at the corners:
   * an address written differently, a project reachable two ways at once, a
   * role that changes while someone is looking at the screen. These are the
   * corners.
   */
  it('an address is matched with its whitespace and case ignored', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(owner, { name: 'Dům', data: ROOF });
    await repo.shareProject(owner, p.id, '  Kolega@Jinde.CZ  ', 'view');

    const colleague = await makeUser(testDb, 'kolega@jinde.cz');
    const got = await repo.getProject(colleague, p.id);
    expect(got.id).toBe(p.id);
  });

  it('sharing with yourself does not demote you', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(owner, { name: 'Dům', data: ROOF });
    await repo.shareProject(owner, p.id, owner.email, 'view');

    // Ownership wins over a read-only share of your own project; otherwise
    // one careless click would lock someone out of their own work.
    await repo.updateProject(owner, p.id, { name: 'Dům Novák' });
    await repo.deleteProject(owner, p.id);
  });

  it('re-sharing with a different level replaces it rather than adding one', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(owner, { name: 'Dům', data: ROOF });
    await repo.shareProject(owner, p.id, 'kolega@jinde.cz', 'edit');
    await repo.shareProject(owner, p.id, 'kolega@jinde.cz', 'view');

    const shares = await repo.listShares(owner, p.id);
    expect(shares).toHaveLength(1);
    expect(shares[0].level).toBe('view');

    // And the downgrade actually bites.
    const colleague = await makeUser(testDb, 'kolega@jinde.cz');
    await expect(
      repo.updateProject(colleague, p.id, { name: 'moje teď' }),
    ).rejects.toThrow();
  });

  it('an organization member who is also shared keeps the better access', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy');
    const member = await makeUser(testDb, 'clen@firma.cz');
    await orgs.inviteMember(owner, org.id, member.email, 'member');

    const p = await repo.createProject(owner, {
      name: 'Hala',
      data: ROOF,
      organizationId: org.id,
    });
    // A read-only share on top of membership must not take editing away.
    await repo.shareProject(owner, p.id, member.email, 'view');
    await repo.updateProject(member, p.id, { name: 'Hala 2' });
  });

  it('sharing an address that is not one is refused', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(owner, { name: 'Dům', data: ROOF });
    for (const bad of ['', '   ', 'kolega', 'kolega.jinde.cz']) {
      await expect(repo.shareProject(owner, p.id, bad, 'view')).rejects.toThrow();
    }
  });

  it('a deleted project is gone for everyone, not only its owner', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const p = await repo.createProject(owner, { name: 'Dům', data: ROOF });
    await repo.shareProject(owner, p.id, 'kolega@jinde.cz', 'edit');
    const colleague = await makeUser(testDb, 'kolega@jinde.cz');
    await repo.getProject(colleague, p.id);

    await repo.deleteProject(owner, p.id);
    await expect(repo.getProject(colleague, p.id)).rejects.toThrow();
    expect(await repo.listProjects(colleague, 'shared')).toHaveLength(0);
  });

  it('demoting an admin takes the powers with it', async () => {
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy');
    const admin = await makeUser(testDb, 'spravce@firma.cz');
    const other = await makeUser(testDb, 'treti@firma.cz');
    await orgs.inviteMember(owner, org.id, admin.email, 'admin');
    await orgs.inviteMember(owner, org.id, other.email, 'member');

    await orgs.removeMember(admin, org.id, other.userId); // allowed as admin
    await orgs.inviteMember(owner, org.id, other.email, 'member');

    await orgs.setRole(owner, org.id, admin.userId, 'member');
    await expect(orgs.removeMember(admin, org.id, other.userId)).rejects.toThrow();
  });

  it('an organization project belongs to nobody in particular', async () => {
    // The person who drew it is not its owner: `ownerUserId` stays null, so
    // leaving does not take it with them and no colleague inherits it.
    const owner = await makeUser(testDb, 'majitel@firma.cz');
    const org = await orgs.createOrganization(owner, 'Krovy');
    const member = await makeUser(testDb, 'kreslic@firma.cz');
    await orgs.inviteMember(owner, org.id, member.email, 'member');

    const p = await repo.createProject(member, {
      name: 'Hala',
      data: ROOF,
      organizationId: org.id,
    });
    expect(p.ownerUserId).toBeNull();
    expect(p.organizationId).toBe(org.id);

    // And it is not in the drawer's personal scope.
    expect(await repo.listProjects(member, 'mine')).toHaveLength(0);
    expect(await repo.listProjects(member, 'org')).toHaveLength(1);
  });

  it('a token belongs to one account and reaches no further', async () => {
    const mine = await makeUser(testDb, 'ja@firma.cz');
    const theirs = await makeUser(testDb, 'oni@jinde.cz');
    const secret = await repo.createProject(theirs, { name: 'Cizí', data: ROOF });

    const { createToken, actorFromRequest } = await import('@/lib/api-tokens');
    const { token } = await createToken(mine, 'notebook');
    const actor = await actorFromRequest(
      new Request('http://localhost/', { headers: { authorization: `Bearer ${token}` } }),
    );

    expect(actor?.userId).toBe(mine.userId);
    expect(actor?.viaMcp).toBe(true);
    await expect(repo.getProject(actor!, secret.id)).rejects.toThrow();
  });

  it('a revoked token stops working, and a made-up one never did', async () => {
    const user = await makeUser(testDb, 'ja@firma.cz');
    const { createToken, revokeToken, listTokens, actorFromRequest } =
      await import('@/lib/api-tokens');
    const { token } = await createToken(user, 'notebook');

    const bearer = (t: string) =>
      new Request('http://localhost/', { headers: { authorization: `Bearer ${t}` } });

    expect(await actorFromRequest(bearer(token))).not.toBeNull();

    const [row] = await listTokens(user);
    await revokeToken(user, row.id);
    expect(await actorFromRequest(bearer(token))).toBeNull();

    for (const nonsense of ['', 'tect_deadbeef', 'Bearer', token.slice(0, -1)]) {
      expect(await actorFromRequest(bearer(nonsense))).toBeNull();
    }
  });
});
