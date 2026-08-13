'use client';

/* The screens nobody wants to see, drawn the way the rest of the app draws.
 *
 * A 404 rendered in Times New Roman on a white page says "the framework gave
 * up". These say "you are still in Tectora, and here is the way back" — so
 * they use the same canvas, the same edge colours and the same words as the
 * editor. The drawings are the point: an outline that never closes *is* a
 * missing page, and a ridge with a break in it *is* something coming apart.
 * A roofer recognises both without reading a line.
 */

import Link from 'next/link';
import { AppHeader } from '@/components/app-header';

export function MessageScreen({
  art,
  title,
  body,
  actions,
  detail,
}: {
  art: React.ReactNode;
  title: string;
  body: string;
  actions: React.ReactNode;
  /** Collapsed technical text — for a bug report, not for reading. */
  detail?: React.ReactNode;
}) {
  return (
    <div style={{ minHeight: '100dvh', display: 'flex', flexDirection: 'column' }}>
      <AppHeader />
      <main
        id="main"
        style={{
          flex: 1,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          gap: 24,
          padding: '48px 28px 72px',
          textAlign: 'center',
        }}
      >
        <div style={{ width: '100%', maxWidth: 320 }}>{art}</div>

        <div style={{ maxWidth: 440 }}>
          <h1
            style={{
              margin: 0,
              fontFamily: 'var(--font-brand), sans-serif',
              fontSize: 26,
              fontWeight: 600,
              color: 'var(--ink)',
            }}
          >
            {title}
          </h1>
          <p
            style={{
              margin: '10px 0 0',
              fontSize: 17,
              lineHeight: 1.55,
              color: 'var(--ink2)',
              textWrap: 'pretty',
            }}
          >
            {body}
          </p>
        </div>

        <div
          style={{
            display: 'flex',
            gap: 10,
            flexWrap: 'wrap',
            justifyContent: 'center',
          }}
        >
          {actions}
        </div>

        {detail}
      </main>
    </div>
  );
}

/**
 * A footprint the roofer never closed: three eaves drawn, the fourth trailing
 * off into nothing. Exactly what the editor shows before the last click — and
 * exactly what a dead link is.
 */
export function OpenOutlineArt() {
  return (
    <svg
      viewBox="0 0 260 150"
      width="100%"
      role="img"
      aria-hidden
      style={{ display: 'block' }}
    >
      <g stroke="var(--grid1)" strokeWidth="1">
        <path d="M0 30h260M0 60h260M0 90h260M0 120h260" />
        <path d="M30 0v150M70 0v150M110 0v150M150 0v150M190 0v150M230 0v150" />
      </g>

      {/* The three edges that exist. */}
      <path
        d="M60 110 L60 40 L200 40 L200 110"
        fill="none"
        stroke="var(--eave)"
        strokeWidth="2.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      {/* The one that does not: it stops, and the rest is guesswork. */}
      <path
        d="M200 110 L140 110"
        fill="none"
        stroke="var(--eave)"
        strokeWidth="2.5"
        strokeLinecap="round"
        strokeDasharray="6 8"
        opacity=".45"
      />

      {[
        [60, 110],
        [60, 40],
        [200, 40],
        [200, 110],
      ].map(([x, y]) => (
        <circle
          key={`${x}-${y}`}
          cx={x}
          cy={y}
          r="4.5"
          fill="var(--canvas)"
          stroke="var(--eave)"
          strokeWidth="2.5"
        />
      ))}

      {/* Where the outline should have come back and did not. */}
      <circle
        cx="140"
        cy="110"
        r="4"
        fill="none"
        stroke="var(--ink3)"
        strokeWidth="1.5"
        strokeDasharray="3 3"
      />
    </svg>
  );
}

/**
 * A hipped roof with the ridge broken open. The geometry is the same one the
 * gallery draws, so the break reads as damage rather than as decoration.
 */
export function BrokenRidgeArt() {
  return (
    <svg
      viewBox="0 0 260 150"
      width="100%"
      role="img"
      aria-hidden
      style={{ display: 'block' }}
    >
      <g stroke="var(--grid1)" strokeWidth="1">
        <path d="M0 30h260M0 60h260M0 90h260M0 120h260" />
        <path d="M30 0v150M70 0v150M110 0v150M150 0v150M190 0v150M230 0v150" />
      </g>

      <path
        d="M50 115 L50 45 L210 45 L210 115 Z"
        fill="var(--surface3)"
        stroke="var(--eave)"
        strokeWidth="2.5"
        strokeLinejoin="round"
      />
      {/* Hips, still doing their job. */}
      <path
        d="M50 45 L95 80 M50 115 L95 80 M210 45 L165 80 M210 115 L165 80"
        fill="none"
        stroke="var(--hip)"
        strokeWidth="2"
        strokeLinecap="round"
      />
      {/* The ridge, torn in the middle. */}
      <path
        d="M95 80 L118 80"
        fill="none"
        stroke="var(--ridge)"
        strokeWidth="3"
        strokeLinecap="round"
      />
      <path
        d="M142 80 L165 80"
        fill="none"
        stroke="var(--ridge)"
        strokeWidth="3"
        strokeLinecap="round"
      />
      <path
        d="M118 80 L124 72 L130 88 L136 72 L142 80"
        fill="none"
        stroke="var(--danger)"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
