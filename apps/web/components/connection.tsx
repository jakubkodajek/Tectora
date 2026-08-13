'use client';

/* Whether there is a signal, and what that means for the work.
 *
 * A roofer on a roof loses the connection constantly, and the honest message
 * is not "you are offline" but "carry on, the calculation is local, only the
 * saving waits". That is why this is a quiet strip rather than a modal: it
 * must not interrupt drawing, because drawing still works.
 *
 * The service worker registration lives here too. Both answer the same
 * question — is this app usable without the network — so they belong in one
 * file rather than two that have to agree.
 */

import { useEffect, useState } from 'react';
import { useI18n } from '@/lib/i18n';

/** Registers the worker once the page is quiet. Renders nothing. */
function useServiceWorker(): void {
  useEffect(() => {
    if (process.env.NODE_ENV !== 'production') return;
    if (!('serviceWorker' in navigator)) return;

    // After load, not during: registration competes with the first render for
    // bandwidth, and the first render is what the user is waiting for.
    const register = () => {
      navigator.serviceWorker.register('/sw.js').catch(() => {
        // A browser that refuses the worker still runs the whole app online.
      });
    };

    if (document.readyState === 'complete') register();
    else {
      window.addEventListener('load', register);
      return () => window.removeEventListener('load', register);
    }
  }, []);
}

/**
 * `navigator.onLine` is famously optimistic — it means "there is an
 * interface", not "there is an internet". It is still the right signal here:
 * the app degrades to local work rather than failing, so a false "online"
 * costs nothing, while a false "offline" would nag someone who is fine.
 */
function useOnline(): boolean {
  const [online, setOnline] = useState(true);

  useEffect(() => {
    setOnline(navigator.onLine);
    const up = () => setOnline(true);
    const down = () => setOnline(false);
    window.addEventListener('online', up);
    window.addEventListener('offline', down);
    return () => {
      window.removeEventListener('online', up);
      window.removeEventListener('offline', down);
    };
  }, []);

  return online;
}

export function ConnectionStatus() {
  const { t } = useI18n();
  const online = useOnline();
  const [restored, setRestored] = useState(false);
  useServiceWorker();

  // "The connection is back" is worth saying once, then getting out of the way.
  useEffect(() => {
    if (online) return;
    return () => setRestored(true);
  }, [online]);

  useEffect(() => {
    if (!restored) return;
    const timer = setTimeout(() => setRestored(false), 4000);
    return () => clearTimeout(timer);
  }, [restored]);

  if (online && !restored) return null;

  const offline = !online;

  return (
    <div
      role="status"
      aria-live="polite"
      style={{
        position: 'fixed',
        left: '50%',
        bottom: 20,
        transform: 'translateX(-50%)',
        zIndex: 60,
        display: 'flex',
        alignItems: 'center',
        gap: 10,
        maxWidth: 'calc(100vw - 32px)',
        padding: '10px 16px',
        borderRadius: 999,
        border: `1px solid ${offline ? 'var(--warn)' : 'var(--ok)'}`,
        background: offline ? 'var(--warnSoft)' : 'var(--okSoft)',
        color: offline ? 'var(--warn)' : 'var(--ok)',
        boxShadow: 'var(--shadow2)',
        fontSize: 14,
        fontWeight: 600,
      }}
    >
      <span
        aria-hidden
        style={{
          width: 8,
          height: 8,
          borderRadius: 999,
          flex: 'none',
          background: 'currentColor',
        }}
      />
      <span>{offline ? t.offline.title : t.offline.restored}</span>
      {offline ? (
        <span style={{ fontWeight: 400, color: 'var(--ink2)' }}>{t.offline.body}</span>
      ) : null}
    </div>
  );
}
