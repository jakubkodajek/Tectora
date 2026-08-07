'use client';

import { useState, useTransition } from 'react';
import { Alert, Button } from '@/components/ui';
import { useI18n } from '@/lib/i18n';
import { ConfirmDialog } from '@/components/dialogs';
import { deleteMyAccountAction, exportMyDataAction } from '@/lib/actions';
import type { ServerErrorCode } from '@/lib/server-errors';

/* The two things a person is entitled to do with their own data.
 *
 * Deletion asks twice — once by opening the dialog, once by confirming — and
 * the dialog says plainly what goes. There is no undo behind this one.
 */
export function AccountData() {
  const { t } = useI18n();
  const [error, setError] = useState<ServerErrorCode | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [pending, run] = useTransition();

  const download = () =>
    run(async () => {
      const r = await exportMyDataAction();
      if (!r.ok) {
        setError(r.error);
        return;
      }
      const blob = new Blob([JSON.stringify(r.data, null, 2)], {
        type: 'application/json',
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `tectora-moje-data-${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
      URL.revokeObjectURL(url);
    });

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
      {error ? <Alert tone="danger" title={t.server[error]} /> : null}

      <div>
        <Button variant="secondary" onClick={download} disabled={pending}>
          {t.gdpr.download}
        </Button>
        <p style={{ margin: '8px 0 0', fontSize: 13, color: 'var(--ink3)', lineHeight: 1.5 }}>
          {t.gdpr.downloadHint}
        </p>
      </div>

      <div>
        <Button variant="danger" onClick={() => setConfirming(true)} disabled={pending}>
          {t.gdpr.deleteAccount}
        </Button>
        <p style={{ margin: '8px 0 0', fontSize: 13, color: 'var(--ink3)', lineHeight: 1.5 }}>
          {t.gdpr.deleteHint}
        </p>
      </div>

      {confirming ? (
        <ConfirmDialog
          title={t.gdpr.confirmTitle}
          body={
            t.gdpr.confirmBody
          }
          confirmLabel={t.gdpr.deleteAccount}
          onCancel={() => setConfirming(false)}
          onConfirm={() => {
            setConfirming(false);
            run(async () => {
              const r = await deleteMyAccountAction();
              if (!r.ok) setError(r.error);
              else window.location.href = '/login';
            });
          }}
        />
      ) : null}
    </div>
  );
}
