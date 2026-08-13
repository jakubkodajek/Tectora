'use client';

import { useEffect, useState, useTransition } from 'react';
import { Alert, Button, Field, Input, Segmented } from '@/components/ui';
import { useI18n } from '@/lib/i18n';
import type { ServerErrorCode } from '@/lib/server-errors';
import { CloseIcon } from '@/components/icons';
import {
  listSharesAction,
  shareProjectAction,
  unshareProjectAction,
} from '@/lib/actions';

/* Sharing one project with named people.
 *
 * Sharing is by email, not by account: a colleague who has never signed in can
 * still be given access, and it takes effect the moment they do. That is why
 * there is no "user not found" here — there is nothing to find yet.
 */

type Share = { email: string; level: 'view' | 'edit' };

export function SharePanel({
  projectId,
  onClose,
}: {
  projectId: string | null;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const [shares, setShares] = useState<Share[]>([]);
  const [email, setEmail] = useState('');
  const [level, setLevel] = useState<'view' | 'edit'>('view');
  const [error, setError] = useState<ServerErrorCode | null>(null);
  const [ready, setReady] = useState(false);
  const [pending, run] = useTransition();

  const reload = () => {
    if (!projectId) {
      setReady(true);
      return;
    }
    listSharesAction(projectId).then((r) => {
      if (r.ok) setShares(r.data as Share[]);
      else setError(r.error);
      setReady(true);
    });
  };

  useEffect(reload, [projectId]);

  return (
    <div
      className="popover"
      role="dialog"
      aria-label={t.share.title}
      style={{ position: 'absolute', right: 16, top: 66, zIndex: 40, width: 340, padding: 16 }}
    >
      <div style={{ display: 'flex', alignItems: 'center', marginBottom: 12 }}>
        <strong style={{ fontSize: 15, color: 'var(--ink)' }}>{t.share.title}</strong>
        <div style={{ flex: 1 }} />
        <button
          type="button"
          onClick={onClose}
          aria-label={t.common.close}
          style={{ border: 'none', background: 'transparent', color: 'var(--ink3)', cursor: 'pointer' }}
        >
          <CloseIcon />
        </button>
      </div>

      {!projectId ? (
        <Alert tone="info" title={t.share.notSavedTitle}>
          {t.share.notSavedBody}
        </Alert>
      ) : (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
          {error ? <Alert tone="danger" title={t.server[error]} /> : null}

          <form
            style={{ display: 'flex', flexDirection: 'column', gap: 10 }}
            onSubmit={(e) => {
              e.preventDefault();
              run(async () => {
                const r = await shareProjectAction(projectId, email, level);
                if (!r.ok) setError(r.error);
                else {
                  setError(null);
                  setEmail('');
                  reload();
                }
              });
            }}
          >
            <Field label="E-mail">
              <Input
                type="email"
                placeholder="kolega@firma.cz"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
              />
            </Field>
            <Segmented
              label={t.share.level}
              options={[
                { value: 'view', label: t.share.levelView },
                { value: 'edit', label: t.share.levelEdit },
              ]}
              value={level}
              onChange={(v) => setLevel(v as 'view' | 'edit')}
            />
            <Button type="submit" variant="secondary" disabled={pending || !email.includes('@')}>
              {t.share.submit}
            </Button>
          </form>

          {!ready ? null : shares.length > 0 ? (
            <ul style={{ margin: 0, padding: 0, listStyle: 'none', display: 'grid', gap: 6 }}>
              {shares.map((s) => (
                <li
                  key={s.email}
                  style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 14 }}
                >
                  <span style={{ flex: 1, minWidth: 0, color: 'var(--ink2)' }}>
                    {s.email}
                    <span style={{ color: 'var(--ink3)' }}>
                      {' '}
                      · {s.level === 'edit' ? t.share.canEdit : t.share.canView}
                    </span>
                  </span>
                  <Button
                    variant="ghost"
                    disabled={pending}
                    onClick={() =>
                      run(async () => {
                        await unshareProjectAction(projectId, s.email);
                        reload();
                      })
                    }
                  >
                    {t.share.revoke}
                  </Button>
                </li>
              ))}
            </ul>
          ) : (
            <p style={{ margin: 0, fontSize: 13, color: 'var(--ink3)' }}>
              {t.share.nobody}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
