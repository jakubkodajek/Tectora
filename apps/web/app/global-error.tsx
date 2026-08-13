'use client';

/* The last screen before a blank tab.
 *
 * This one replaces the root layout, so there is no provider, no dictionary
 * and no guarantee the stylesheet ever loaded — every colour here is written
 * out by hand for that reason, and the text is the default language, because
 * the code that knows which language the user chose is exactly the code that
 * just failed.
 *
 * It is deliberately the plainest file in the app. Anything clever here would
 * be another thing that can break at the moment nothing else is working.
 */

import { cs } from '@/lib/i18n/cs';

export default function GlobalError({
  error,
  reset,
}: {
  error: Error & { digest?: string };
  reset: () => void;
}) {
  return (
    <html lang="cs">
      <body
        style={{
          margin: 0,
          minHeight: '100dvh',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          padding: 24,
          background: '#f6f7f9',
          color: '#0f1419',
          fontFamily: 'system-ui, -apple-system, Segoe UI, sans-serif',
          textAlign: 'center',
        }}
      >
        <div style={{ maxWidth: 420 }}>
          <svg width="44" height="44" viewBox="0 0 32 32" fill="none" aria-hidden>
            <path
              d="M4 22 L16 8 L28 22"
              stroke="#2563eb"
              strokeWidth="3"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
          <h1 style={{ margin: '18px 0 0', fontSize: 24, fontWeight: 600 }}>
            {cs.errorPage.fatalTitle}
          </h1>
          <p style={{ margin: '10px 0 22px', fontSize: 16, lineHeight: 1.55, color: '#4a5560' }}>
            {cs.errorPage.fatalBody}
          </p>
          <button
            type="button"
            onClick={reset}
            style={{
              minHeight: 44,
              padding: '0 20px',
              border: 'none',
              borderRadius: 10,
              background: '#2563eb',
              color: '#ffffff',
              fontSize: 16,
              fontWeight: 600,
              cursor: 'pointer',
            }}
          >
            {cs.errorPage.reload}
          </button>
          {error.digest ? (
            <p style={{ marginTop: 20, fontSize: 12, color: '#8a939e', userSelect: 'all' }}>
              {error.digest}
            </p>
          ) : null}
        </div>
      </body>
    </html>
  );
}
