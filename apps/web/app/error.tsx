'use client';

import Link from 'next/link';
import { useEffect } from 'react';
import { BrokenRidgeArt, MessageScreen } from '@/components/message-screen';
import { useI18n } from '@/lib/i18n';

/**
 * The recoverable error boundary.
 *
 * `reset()` re-renders the segment without a full reload, which matters: the
 * editor holds an unsaved footprint in React state, and a reload would throw
 * it away. So "try again" is offered first, and going back to the library
 * second.
 */
export default function ErrorScreen({
  error,
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  const { t } = useI18n();

  useEffect(() => {
    // The user gets a sentence; the console gets the truth.
    console.error('Screen failed to render:', error);
  }, [error]);

  return (
    <MessageScreen
      art={<BrokenRidgeArt />}
      title={t.errorPage.title}
      body={t.errorPage.body}
      actions={
        <>
          <button type="button" className="btn btn-primary" onClick={reset}>
            {t.errorPage.retry}
          </button>
          <Link href="/" className="btn btn-secondary" style={{ textDecoration: 'none' }}>
            {t.notFound.toLibrary}
          </Link>
        </>
      }
      detail={
        // The digest is the only handle on a production error — the message
        // itself is stripped from the client bundle by Next.
        error.digest ? (
          <details style={{ fontSize: 13, color: 'var(--ink3)' }}>
            <summary style={{ cursor: 'pointer' }}>{t.errorPage.detail}</summary>
            <code
              style={{
                display: 'block',
                marginTop: 8,
                padding: '8px 10px',
                background: 'var(--surface3)',
                borderRadius: 8,
                userSelect: 'all',
              }}
            >
              {error.digest}
            </code>
          </details>
        ) : null
      }
    />
  );
}
