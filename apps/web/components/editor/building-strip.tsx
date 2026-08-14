'use client';

import { useState } from 'react';
import type { BuildingData } from '@tectora/core';
import type { BuildingOutcome } from '@/lib/use-buildings';
import { fill, useI18n } from '@/lib/i18n';
import { BuildingIcon, CloseIcon } from '@/components/icons';

/* Choosing which building is being edited.
 *
 * A tab per building rather than a dropdown: with three or four of them the
 * whole project stays visible, and switching is one click instead of two.
 * A building that will not compute is flagged here, because that is where the
 * user is looking when they wonder why the totals seem short.
 */

export function BuildingStrip({
  buildings,
  active,
  outcomes,
  onSelect,
  onAdd,
  onRemove,
  onRename,
}: {
  buildings: BuildingData[];
  active: number;
  outcomes: BuildingOutcome[];
  onSelect: (i: number) => void;
  onAdd: () => void;
  onRemove: (i: number) => void;
  onRename: (i: number, name: string) => void;
}) {
  const { t } = useI18n();
  const [editing, setEditing] = useState<number | null>(null);
  const [draft, setDraft] = useState('');

  const label = (b: BuildingData, i: number) =>
    b.name?.trim() || fill(t.editor.buildingN, { n: i + 1 });

  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        gap: 6,
        padding: '8px 18px',
        background: 'var(--surface)',
        borderBottom: '1px solid var(--line)',
        overflowX: 'auto',
      }}
      role="tablist"
      aria-label={t.editor.buildings}
    >
      {buildings.map((b, i) => {
        const chosen = i === active;
        const broken = outcomes[i]?.ok === false;
        return (
          <div key={i} style={{ display: 'flex', alignItems: 'center' }}>
            {editing === i ? (
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  onRename(i, draft.trim());
                  setEditing(null);
                }}
              >
                <input
                  className="input"
                  autoFocus
                  value={draft}
                  aria-label={t.editor.buildingName}
                  onChange={(e) => setDraft(e.target.value)}
                  onBlur={() => {
                    onRename(i, draft.trim());
                    setEditing(null);
                  }}
                  style={{ width: 140, minHeight: 34 }}
                />
              </form>
            ) : (
              <button
                type="button"
                role="tab"
                aria-selected={chosen}
                onClick={() => onSelect(i)}
                onDoubleClick={() => {
                  setEditing(i);
                  setDraft(label(b, i));
                }}
                title={t.editor.renameHint}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 7,
                  minHeight: 34,
                  padding: '0 12px',
                  borderRadius: 8,
                  border: '1px solid',
                  borderColor: chosen ? 'var(--accent)' : 'var(--line)',
                  background: chosen ? 'var(--accentSoft)' : 'transparent',
                  color: chosen ? 'var(--accent)' : 'var(--ink2)',
                  fontSize: 14,
                  fontWeight: chosen ? 600 : 400,
                  cursor: 'pointer',
                  whiteSpace: 'nowrap',
                }}
              >
                {broken && (
                  <span
                    aria-label={t.editor.buildingFailed}
                    title={t.editor.buildingFailedHint}
                    style={{ color: 'var(--danger)' }}
                  >
                    ⚠
                  </span>
                )}
                {label(b, i)}
              </button>
            )}

            {buildings.length > 1 && (
              <button
                type="button"
                onClick={() => onRemove(i)}
                aria-label={`Smazat ${label(b, i)}`}
                title={t.editor.removeBuilding}
                style={{
                  border: 'none',
                  background: 'transparent',
                  color: 'var(--ink3)',
                  cursor: 'pointer',
                  padding: '0 4px',
                  fontSize: 14,
                }}
              >
                <CloseIcon size={14} />
              </button>
            )}
          </div>
        );
      })}

      <button
        type="button"
        onClick={onAdd}
        className="btn btn-ghost"
        style={{ minHeight: 34, whiteSpace: 'nowrap' }}
      >
        <BuildingIcon />
        {t.editor.newBuilding}
      </button>
    </div>
  );
}
