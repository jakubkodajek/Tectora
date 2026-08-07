'use client';

import { useState } from 'react';
import { addRelativePoint, type Direction, type Outline } from '@/lib/edit-geometry';
import { fill, useI18n } from '@/lib/i18n';

/* Drawing from a survey rather than by eye.
 *
 * A roofer reading a drawing knows "12 to the right, 8 up, 12 back". Clicking
 * that in and hoping the snap catches it is a good way to be 5 cm out; typing
 * the number is not. The arrows follow the plan, so up is north.
 */

const ARROWS: { dir: Direction; glyph: string; column: number; row: number }[] = [
  { dir: 'up', glyph: '↑', column: 2, row: 1 },
  { dir: 'left', glyph: '←', column: 1, row: 2 },
  { dir: 'right', glyph: '→', column: 3, row: 2 },
  { dir: 'down', glyph: '↓', column: 2, row: 3 },
];

export function PreciseEntry({
  state,
  onChange,
  disabled,
}: {
  state: Outline;
  onChange: (next: Outline) => void;
  disabled?: boolean;
}) {
  const { t } = useI18n();
  const [draft, setDraft] = useState('3');
  const length = Number.parseFloat(draft.replace(',', '.'));
  const usable = Number.isFinite(length) && length > 0 && !disabled;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
      <label style={{ fontSize: 14, color: 'var(--ink2)' }}>
        {t.gallery.length}
        <input
          className="input input-numeric"
          value={draft}
          inputMode="decimal"
          disabled={disabled}
          aria-label={t.editor.nextRunMetres}
          onChange={(e) => setDraft(e.target.value)}
          onFocus={(e) => e.currentTarget.select()}
          style={{ marginTop: 6, width: '100%' }}
        />
      </label>

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(3, 40px)',
          gridTemplateRows: 'repeat(3, 40px)',
          gap: 6,
          justifyContent: 'center',
        }}
      >
        {ARROWS.map((a) => (
          <button
            key={a.dir}
            type="button"
            className="btn"
            disabled={!usable}
            aria-label={fill(t.editor.stepMetres, { dir: t.directions[a.dir], n: draft })}
            onClick={() => onChange(addRelativePoint(state, a.dir, length))}
            style={{
              gridColumn: a.column,
              gridRow: a.row,
              minHeight: 40,
              padding: 0,
              fontSize: 17,
              justifyContent: 'center',
            }}
          >
            {a.glyph}
          </button>
        ))}
      </div>

      <p style={{ margin: 0, fontSize: 13, color: 'var(--ink3)', lineHeight: 1.5 }}>
        {disabled
          ? t.editor.preciseClosed
          : t.editor.preciseHint}
      </p>
    </div>
  );
}
