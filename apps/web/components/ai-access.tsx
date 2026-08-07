'use client';

import { useEffect, useState, useTransition } from 'react';
import { Alert, Button, Field, Input } from '@/components/ui';
import { fill, useI18n } from '@/lib/i18n';
import { createTokenAction, listTokensAction, revokeTokenAction } from '@/lib/token-actions';
import type { ServerErrorCode } from '@/lib/server-errors';

type TokenRow = {
  id: string;
  label: string;
  hint: string;
  lastUsedAt: Date | null;
  revokedAt: Date | null;
};

/**
 * Token management for the MCP server.
 *
 * A newly created token is shown only once — hence the prominent display and
 * the warning that nobody will ever see it again.
 */
export function AiAccess() {
  const { t, d } = useI18n();
  const [tokens, setTokens] = useState<TokenRow[]>([]);
  const [label, setLabel] = useState('');
  const [fresh, setFresh] = useState<string | null>(null);
  const [error, setError] = useState<ServerErrorCode | null>(null);
  const [ready, setReady] = useState(false);
  const [pending, start] = useTransition();

  // Tokens load in the browser — Settings is a client screen because of the
  // theme switcher, so there is nowhere to hand them in from the server.
  useEffect(() => {
    let live = true;
    listTokensAction().then((r) => {
      if (!live) return;
      if (r.ok) setTokens(r.data);
      else setError(r.error);
      setReady(true);
    });
    return () => {
      live = false;
    };
  }, []);

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      <p style={{ margin: 0, fontSize: 15, color: 'var(--ink2)', lineHeight: 1.55 }}>
        {t.ai.intro}
      </p>

      {fresh ? (
        <Alert tone="warn" title={t.ai.copyNow}>
          <code
            style={{
              display: 'block',
              marginTop: 8,
              padding: '10px 12px',
              background: 'var(--surface3)',
              borderRadius: 8,
              fontSize: 13,
              wordBreak: 'break-all',
              userSelect: 'all',
            }}
          >
            {fresh}
          </code>
          <span style={{ display: 'block', marginTop: 8, fontSize: 14 }}>
            {t.ai.copyNowBody}
          </span>
        </Alert>
      ) : null}

      {error ? <Alert tone="danger" title={t.server[error]} /> : null}

      <form
        style={{ display: 'flex', gap: 10, alignItems: 'flex-end' }}
        onSubmit={(e) => {
          e.preventDefault();
          setError(null);
          start(async () => {
            const r = await createTokenAction(label);
            if (!r.ok) {
              setError(r.error);
              return;
            }
            setFresh(r.data.token);
            setTokens((rows) => [r.data.record, ...rows]);
            setLabel('');
          });
        }}
      >
        <div style={{ flex: 1 }}>
          <Field label={t.ai.label}>
            <Input
              placeholder={t.ai.labelPlaceholder}
              value={label}
              onChange={(e) => setLabel(e.target.value)}
            />
          </Field>
        </div>
        <Button type="submit" variant="secondary" disabled={pending || !label.trim()}>
          {t.ai.create}
        </Button>
      </form>

      {!ready ? null : tokens.length > 0 ? (
        <ul style={{ margin: 0, padding: 0, listStyle: 'none', display: 'grid', gap: 8 }}>
          {tokens.map((token) => (
            <li
              key={token.id}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 12,
                padding: '10px 12px',
                border: '1px solid var(--line)',
                borderRadius: 8,
                opacity: token.revokedAt ? 0.5 : 1,
              }}
            >
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{ fontSize: 15, fontWeight: 600, color: 'var(--ink)' }}>
                  {token.label}
                </div>
                <div style={{ fontSize: 13, color: 'var(--ink3)' }}>
                  …{token.hint} ·{' '}
                  {token.revokedAt
                    ? t.ai.revoked
                    : token.lastUsedAt
                      ? fill(t.ai.usedAt, { date: d(token.lastUsedAt) })
                      : t.ai.neverUsed}
                </div>
              </div>
              {token.revokedAt ? null : (
                <Button
                  variant="ghost"
                  disabled={pending}
                  onClick={() =>
                    start(async () => {
                      await revokeTokenAction(token.id);
                      setTokens((rows) =>
                        rows.map((r) =>
                          r.id === token.id ? { ...r, revokedAt: new Date() } : r,
                        ),
                      );
                    })
                  }
                >
                  {t.common.revoke}
                </Button>
              )}
            </li>
          ))}
        </ul>
      ) : (
        <p style={{ margin: 0, fontSize: 14, color: 'var(--ink3)' }}>
          {t.ai.none}
        </p>
      )}
    </div>
  );
}
