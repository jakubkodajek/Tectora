'use client';

import { fill, useI18n } from '@/lib/i18n';
import type { SaveState } from '@/lib/use-project';

/* Whether the work is safe.
 *
 * The one state that must never be quiet is `error`. Everything else can be a
 * grey line of text; a failed save has to look wrong, because the user is
 * about to close the tab believing their roof is stored.
 */

export function SaveStatus({ state }: { state: SaveState }) {
  const { t, time } = useI18n();
  if (state.kind === 'idle') return null;

  if (state.kind === 'error') {
    return (
      <span
        role="alert"
        style={{
          display: 'inline-flex', alignItems: 'center', gap: 6, padding: '4px 10px',
          borderRadius: 999, fontSize: 13, fontWeight: 600,
          background: 'var(--dangerSoft)', color: 'var(--danger)',
        }}
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" aria-hidden>
          <path d="M12 8v5M12 17h.01" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
          <circle cx="12" cy="12" r="9" stroke="currentColor" strokeWidth="2" />
        </svg>
        {t.editor.notSaved} — {t.server[state.code]}
      </span>
    );
  }

  const label =
    state.kind === 'saving'
      ? t.editor.saving
      : state.kind === 'saved'
        ? fill(t.editor.savedAt, { time: time(state.at) })
        : t.editor.unsaved;

  return (
    <span
      // Announced politely: it changes often and must not interrupt drawing.
      role="status"
      aria-live="polite"
      style={{ fontSize: 13, color: 'var(--ink3)', whiteSpace: 'nowrap' }}
    >
      {label}
    </span>
  );
}
