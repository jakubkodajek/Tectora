'use client';

/* Keyboard shortcuts, and the card that explains them.
 *
 * A roofer who uses this daily should not be reaching for the mouse to swap
 * between drawing and setting pitches. But an undiscoverable shortcut is
 * worse than none — it only rewards whoever already read the source. Hence
 * the card under `?`, and the hint on it.
 *
 * The bindings live here rather than in the editor so that the list on screen
 * and the keys that actually fire come from the same array. They cannot drift
 * apart, because there is only one of them.
 */

import { useEffect } from 'react';
import { useI18n } from '@/lib/i18n';
import type { Dictionary } from '@/lib/i18n/cs';
import { CloseIcon } from '@/components/icons';

export type ShortcutAction =
  | 'undo'
  | 'redo'
  | 'draw'
  | 'points'
  | 'edges'
  | 'facePitch'
  | 'save'
  | 'toggle3d'
  | 'zoomFit'
  | 'help';

type Binding = {
  action: ShortcutAction;
  /** `event.key`, lower-cased. */
  key: string;
  /** Requires Ctrl (or Cmd on a Mac). */
  mod?: boolean;
  shift?: boolean;
  /** What the card shows. Written out, not derived — `⌘` is not `Ctrl`. */
  label: string;
};

export const BINDINGS: Binding[] = [
  { action: 'undo', key: 'z', mod: true, label: 'Ctrl Z' },
  { action: 'redo', key: 'y', mod: true, label: 'Ctrl Y' },
  { action: 'draw', key: '1', label: '1' },
  { action: 'points', key: '2', label: '2' },
  { action: 'edges', key: '3', label: '3' },
  { action: 'facePitch', key: '4', label: '4' },
  { action: 'save', key: 's', mod: true, label: 'Ctrl S' },
  { action: 'toggle3d', key: 'd', label: 'D' },
  { action: 'zoomFit', key: 'f', label: 'F' },
  { action: 'help', key: '?', shift: true, label: '?' },
];

/** Typing into a field means the keys belong to the field. */
const isTyping = (target: EventTarget | null): boolean => {
  const el = target as HTMLElement | null;
  if (!el) return false;
  return (
    /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName) || el.isContentEditable === true
  );
};

export function useShortcuts(run: (action: ShortcutAction) => void): void {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (isTyping(e.target)) return;
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();

      // Redo has a second spelling everyone expects; it is not worth its own
      // row on the card, so it is handled beside the first.
      if (mod && e.shiftKey && key === 'z') {
        e.preventDefault();
        run('redo');
        return;
      }

      for (const b of BINDINGS) {
        if (b.key !== key) continue;
        if (Boolean(b.mod) !== mod) continue;
        // Shift is only ever *required*, never forbidden — `?` is a shifted
        // key on most layouts and an unshifted one on some.
        if (b.shift && !e.shiftKey) continue;
        if (!b.shift && e.shiftKey && !b.mod) continue;
        e.preventDefault();
        run(b.action);
        return;
      }
    };

    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [run]);
}

export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  const rows: { label: string; text: string }[] = [
    ...BINDINGS.map((b) => ({
      label: b.label,
      text: t.shortcuts[b.action as keyof Dictionary['shortcuts']] as string,
    })),
    { label: 'Esc', text: t.shortcuts.escape },
  ];

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={t.shortcuts.title}
      onClick={onClose}
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 80,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        padding: 24,
        background: 'rgba(15, 20, 25, .45)',
      }}
    >
      <div
        className="panel"
        onClick={(e) => e.stopPropagation()}
        style={{ width: 'min(420px, 100%)', padding: 22, maxHeight: '80dvh', overflow: 'auto' }}
      >
        <div style={{ display: 'flex', alignItems: 'baseline', gap: 10, marginBottom: 16 }}>
          <strong style={{ fontSize: 17, color: 'var(--ink)' }}>{t.shortcuts.title}</strong>
          <div style={{ flex: 1 }} />
          <button
            type="button"
            onClick={onClose}
            aria-label={t.common.close}
            style={{
              border: 'none',
              background: 'transparent',
              color: 'var(--ink3)',
              cursor: 'pointer',
              fontSize: 18,
            }}
          >
            <CloseIcon />
          </button>
        </div>

        <dl style={{ margin: 0, display: 'flex', flexDirection: 'column', gap: 2 }}>
          {rows.map((r, i) => (
            <div
              key={r.label}
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 16,
                padding: '9px 2px',
                borderTop: i === 0 ? 'none' : '1px solid var(--line2)',
              }}
            >
              <dt style={{ fontSize: 15, color: 'var(--ink2)' }}>{r.text}</dt>
              <dd style={{ margin: 0 }}>
                <kbd
                  style={{
                    display: 'inline-block',
                    padding: '3px 8px',
                    border: '1px solid var(--line)',
                    borderBottomWidth: 2,
                    borderRadius: 6,
                    background: 'var(--surface3)',
                    color: 'var(--ink)',
                    fontFamily: 'inherit',
                    fontSize: 13,
                    fontWeight: 600,
                    whiteSpace: 'nowrap',
                  }}
                >
                  {r.label}
                </kbd>
              </dd>
            </div>
          ))}
        </dl>
      </div>
    </div>
  );
}
