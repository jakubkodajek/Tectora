'use client';

import { useEffect, useState, useTransition } from 'react';
import { Alert, Button, Field, Input, Segmented } from '@/components/ui';
import { fill, useI18n } from '@/lib/i18n';
import type { ServerErrorCode } from '@/lib/server-errors';
import {
  createOrganizationAction,
  inviteMemberAction,
  listMembersAction,
  myOrganizationsAction,
  removeMemberAction,
  setEmailDomainAction,
  setRoleAction,
} from '@/lib/actions';

/* Organizations, members and roles.
 *
 * The permission rules live on the server and are tested there. This screen
 * only ever *offers* what the current role allows — an owner sees the domain
 * rule, an admin does not — but it never decides. A hidden button is a
 * courtesy, not a defence: the server refuses regardless.
 */

type Role = 'owner' | 'admin' | 'member';

type Org = { id: string; name: string; emailDomain: string | null; role: Role };
type Member = {
  userId: string;
  name: string | null;
  email: string;
  role: Role;
};

export function Organizations() {
  const { t } = useI18n();
  const [orgs, setOrgs] = useState<Org[]>([]);
  const [chosen, setChosen] = useState<string | null>(null);
  const [members, setMembers] = useState<Member[]>([]);
  const [error, setError] = useState<ServerErrorCode | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [ready, setReady] = useState(false);
  const [pending, run] = useTransition();

  const [newName, setNewName] = useState('');
  const [inviteEmail, setInviteEmail] = useState('');
  const [inviteRole, setInviteRole] = useState<'member' | 'admin'>('member');
  const [domain, setDomain] = useState('');

  const current = orgs.find((o) => o.id === chosen) ?? null;

  const reload = () =>
    myOrganizationsAction().then((r) => {
      if (r.ok) {
        setOrgs(r.data as Org[]);
        setChosen((c) => c ?? r.data[0]?.id ?? null);
      } else setError(r.error);
      setReady(true);
    });

  useEffect(() => {
    void reload();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!chosen) {
      setMembers([]);
      return;
    }
    setDomain(current?.emailDomain ?? '');
    listMembersAction(chosen).then((r) => {
      if (r.ok) setMembers(r.data as Member[]);
      else setError(r.error);
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chosen, orgs]);

  const after = (r: { ok: boolean; error?: ServerErrorCode }, message?: string) => {
    if (!r.ok) setError(r.error ?? 'unexpected');
    else {
      setError(null);
      if (message) setNotice(message);
      void reload();
    }
  };

  if (!ready) return null;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 18 }}>
      {error ? <Alert tone="danger" title={t.server[error]} /> : null}
      {notice ? <Alert tone="ok" title={notice} /> : null}

      {orgs.length === 0 ? (
        <p style={{ margin: 0, fontSize: 15, color: 'var(--ink2)', lineHeight: 1.55 }}>
          {t.org.none}
        </p>
      ) : (
        <Field label={t.org.chosen}>
          <Segmented
            label={t.org.chosen}
            options={orgs.map((o) => ({ value: o.id, label: o.name }))}
            value={chosen ?? orgs[0].id}
            onChange={setChosen}
          />
        </Field>
      )}

      <form
        style={{ display: 'flex', gap: 10, alignItems: 'flex-end' }}
        onSubmit={(e) => {
          e.preventDefault();
          run(async () => {
            after(await createOrganizationAction(newName), t.org.created);
            setNewName('');
          });
        }}
      >
        <div style={{ flex: 1 }}>
          <Field label={t.org.create}>
            <Input
              placeholder={t.org.createPlaceholder}
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
            />
          </Field>
        </div>
        <Button type="submit" variant="secondary" disabled={pending || newName.trim().length < 2}>
          {t.org.createButton}
        </Button>
      </form>

      {current ? (
        <>
          <div>
            <h3 style={{ margin: '0 0 10px', fontSize: 15, fontWeight: 600 }}>
              {fill(t.org.members, { n: members.length })}
            </h3>
            <ul style={{ margin: 0, padding: 0, listStyle: 'none', display: 'grid', gap: 8 }}>
              {members.map((m) => (
                <li
                  key={m.userId}
                  style={{
                    display: 'flex', alignItems: 'center', gap: 12,
                    padding: '10px 12px', border: '1px solid var(--line)', borderRadius: 8,
                  }}
                >
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontSize: 15, color: 'var(--ink)' }}>
                      {m.name ?? m.email}
                    </div>
                    <div style={{ fontSize: 13, color: 'var(--ink3)' }}>
                      {m.email} ·{' '}
                      {m.role === 'owner'
                        ? t.org.roleOwner
                        : m.role === 'admin'
                          ? t.org.roleAdmin
                          : t.org.roleMember}
                    </div>
                  </div>

                  {/* Only an owner may change roles, and never their own. */}
                  {current.role === 'owner' && m.role !== 'owner' ? (
                    <Button
                      variant="ghost"
                      disabled={pending}
                      onClick={() =>
                        run(async () =>
                          after(
                            await setRoleAction(
                              current.id,
                              m.userId,
                              m.role === 'admin' ? 'member' : 'admin',
                            ),
                          ),
                        )
                      }
                    >
                      {m.role === 'admin' ? t.org.toMember : t.org.toAdmin}
                    </Button>
                  ) : null}

                  {current.role !== 'member' && m.role !== 'owner' ? (
                    <Button
                      variant="ghost"
                      disabled={pending}
                      onClick={() =>
                        run(async () => after(await removeMemberAction(current.id, m.userId)))
                      }
                    >
                      {t.common.remove}
                    </Button>
                  ) : null}
                </li>
              ))}
            </ul>
          </div>

          {current.role !== 'member' ? (
            <form
              style={{ display: 'flex', gap: 10, alignItems: 'flex-end', flexWrap: 'wrap' }}
              onSubmit={(e) => {
                e.preventDefault();
                run(async () => {
                  const r = await inviteMemberAction(current.id, inviteEmail, inviteRole);
                  after(
                    r,
                    r.ok && (r.data as { joined: boolean }).joined
                      ? t.org.joined
                      : t.org.invited,
                  );
                  setInviteEmail('');
                });
              }}
            >
              <div style={{ flex: 1, minWidth: 200 }}>
                <Field label={t.org.invite}>
                  <Input
                    type="email"
                    placeholder={t.share.emailPlaceholder}
                    value={inviteEmail}
                    onChange={(e) => setInviteEmail(e.target.value)}
                  />
                </Field>
              </div>
              <Segmented
                label={t.org.role}
                options={[
                  { value: 'member', label: t.org.roleMember },
                  { value: 'admin', label: t.org.roleAdmin },
                ]}
                value={inviteRole}
                onChange={(v) => setInviteRole(v as 'member' | 'admin')}
              />
              <Button type="submit" variant="secondary" disabled={pending || !inviteEmail.includes('@')}>
                {t.org.inviteButton}
              </Button>
            </form>
          ) : null}

          {/* A domain rule lets in everyone at that company, so only an owner sets it. */}
          {current.role === 'owner' ? (
            <form
              style={{ display: 'flex', gap: 10, alignItems: 'flex-end' }}
              onSubmit={(e) => {
                e.preventDefault();
                run(async () =>
                  after(
                    await setEmailDomainAction(current.id, domain.trim() || null),
                    domain.trim()
                      ? fill(t.org.domainOn, { domain: domain.trim() })
                      : t.org.domainOff,
                  ),
                );
              }}
            >
              <div style={{ flex: 1 }}>
                <Field
                  label={t.org.domain}
                  hint={t.org.domainHint}
                >
                  <Input
                    placeholder="firma.cz"
                    value={domain}
                    onChange={(e) => setDomain(e.target.value)}
                  />
                </Field>
              </div>
              <Button type="submit" variant="ghost" disabled={pending}>
                {t.common.save}
              </Button>
            </form>
          ) : null}
        </>
      ) : null}
    </div>
  );
}
