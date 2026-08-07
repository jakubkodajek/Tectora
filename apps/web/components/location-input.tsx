'use client';

import { useEffect, useRef, useState } from 'react';
import { Input } from '@/components/ui';
import type { Place } from '@/app/api/places/route';
import { useI18n } from '@/lib/i18n';

/* The location field, with suggestions.
 *
 * It is a plain text box that happens to offer help. Typing anything and
 * moving on always works — the suggestions are never required, so a roofer on
 * a site with no signal is not stuck. That is also what happens when the
 * lookup fails: the list simply does not appear.
 */

/** How long the typing has to pause before a lookup is worth making. */
const DEBOUNCE_MS = 350;

export function LocationInput({
  value,
  onChange,
  onPick,
}: {
  value: string;
  onChange: (v: string) => void;
  /** Fired when a suggestion is chosen, with its coordinates. */
  onPick?: (place: Place) => void;
}) {
  const { t } = useI18n();
  const [places, setPlaces] = useState<Place[]>([]);
  const [open, setOpen] = useState(false);
  const [highlight, setHighlight] = useState(-1);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (timer.current) clearTimeout(timer.current);
    const q = value.trim();
    if (q.length < 3) {
      setPlaces([]);
      return;
    }

    let live = true;
    timer.current = setTimeout(() => {
      fetch(`/api/places?q=${encodeURIComponent(q)}`)
        .then((r) => r.json())
        .then((d: { places?: Place[] }) => {
          if (!live) return;
          setPlaces(d.places ?? []);
          setHighlight(-1);
        })
        // A failed lookup is not an error the user needs to see; the field
        // keeps working as plain text.
        .catch(() => setPlaces([]));
    }, DEBOUNCE_MS);

    return () => {
      live = false;
      if (timer.current) clearTimeout(timer.current);
    };
  }, [value]);

  // Clicking anywhere else puts the list away.
  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      if (box.current && !box.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', onDown);
    return () => document.removeEventListener('mousedown', onDown);
  }, []);

  const choose = (p: Place) => {
    onChange(p.name);
    onPick?.(p);
    setOpen(false);
  };

  const showing = open && places.length > 0;

  return (
    <div ref={box} style={{ position: 'relative' }}>
      <Input
        placeholder={t.editor.locationPlaceholder}
        value={value}
        role="combobox"
        aria-expanded={showing}
        aria-autocomplete="list"
        onChange={(e) => {
          onChange(e.target.value);
          setOpen(true);
        }}
        onFocus={() => setOpen(true)}
        onKeyDown={(e) => {
          if (!showing) return;
          if (e.key === 'ArrowDown') {
            e.preventDefault();
            setHighlight((h) => Math.min(places.length - 1, h + 1));
          } else if (e.key === 'ArrowUp') {
            e.preventDefault();
            setHighlight((h) => Math.max(-1, h - 1));
          } else if (e.key === 'Enter' && highlight >= 0) {
            e.preventDefault();
            choose(places[highlight]);
          } else if (e.key === 'Escape') {
            setOpen(false);
          }
        }}
      />

      {showing ? (
        <ul
          role="listbox"
          style={{
            position: 'absolute', left: 0, right: 0, top: '100%', zIndex: 30,
            margin: '4px 0 0', padding: 4, listStyle: 'none',
            background: 'var(--surface)', border: '1px solid var(--line)',
            borderRadius: 10, boxShadow: 'var(--shadow2)', maxHeight: 240,
            overflowY: 'auto',
          }}
        >
          {places.map((p, i) => (
            <li key={`${p.lat},${p.lon}`}>
              <button
                type="button"
                role="option"
                aria-selected={i === highlight}
                onMouseEnter={() => setHighlight(i)}
                onClick={() => choose(p)}
                style={{
                  display: 'block', width: '100%', textAlign: 'left',
                  padding: '8px 10px', border: 'none', borderRadius: 7,
                  background: i === highlight ? 'var(--surface3)' : 'transparent',
                  color: 'var(--ink)', fontSize: 14, cursor: 'pointer',
                }}
              >
                {p.name}
              </button>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
