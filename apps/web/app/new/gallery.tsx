'use client';

import Link from 'next/link';
import { ROOF_SHAPES } from '@/lib/roof-shapes';
import { useI18n } from '@/lib/i18n';

/** Screen 04 — level 1 of the UI. Recognition by picture, not by name. */
export function ShapeGallery() {
  const { t } = useI18n();
  return (
    <div style={{ minHeight: '100dvh', display: 'flex', flexDirection: 'column' }}>
      <header
        style={{
          height: 64,
          flex: 'none',
          display: 'flex',
          alignItems: 'center',
          gap: 14,
          padding: '0 22px',
          background: 'var(--surface)',
          borderBottom: '1px solid var(--line)',
        }}
      >
        <Link href="/" className="btn btn-ghost" style={{ textDecoration: 'none', minHeight: 44 }}>
          <svg width="17" height="17" viewBox="0 0 24 24" fill="none" aria-hidden>
            <path
              d="M15 5l-7 7 7 7"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
          {t.common.back}
        </Link>
        <div style={{ width: 1, height: 22, background: 'var(--line)' }} />
        <span style={{ fontSize: 17, fontWeight: 600, color: 'var(--ink)' }}>{t.gallery.title}</span>
        <div style={{ flex: 1 }} />
        <span style={{ fontSize: 15, color: 'var(--ink3)' }}>{t.gallery.stepOne}</span>
      </header>

      <main id="main" style={{ flex: 1, overflow: 'auto', padding: '32px 28px 44px' }}>
        <div style={{ maxWidth: 1180, margin: '0 auto' }}>
          <h1
            style={{
              margin: 0,
              fontFamily: 'var(--font-brand), sans-serif',
              fontSize: 28,
              fontWeight: 600,
              color: 'var(--ink)',
            }}
          >
            {t.gallery.pickShape}
          </h1>
          <p style={{ margin: '8px 0 28px', fontSize: 17, color: 'var(--ink2)' }}>
            {t.gallery.pickShapeBody}
          </p>

          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fill, minmax(240px, 1fr))',
              gap: 18,
            }}
          >
            {ROOF_SHAPES.map((shape) => (
              <Link
                key={shape.id}
                href={`/new/${shape.id}`}
                className="shape-tile"
                style={{
                  border: '1.5px solid var(--line)',
                  borderRadius: 12,
                  background: 'var(--surface)',
                  overflow: 'hidden',
                  display: 'flex',
                  flexDirection: 'column',
                  textAlign: 'left',
                  textDecoration: 'none',
                  color: 'inherit',
                }}
              >
                <div style={{ background: 'var(--surface2)', borderBottom: '1px solid var(--line2)' }}>
                  <svg
                    width="100%"
                    height="150"
                    viewBox="0 0 200 172"
                    aria-hidden
                    dangerouslySetInnerHTML={{ __html: shape.svg }}
                  />
                </div>
                <div
                  style={{
                    padding: '13px 15px',
                    minHeight: 52,
                    display: 'flex',
                    alignItems: 'center',
                  }}
                >
                  <span style={{ fontSize: 16, fontWeight: 600, color: 'var(--ink)' }}>
                    {t.shapes[shape.id]}
                  </span>
                </div>
              </Link>
            ))}
          </div>

          <p style={{ marginTop: 28, fontSize: 16, color: 'var(--ink2)' }}>
            {t.gallery.missingShape}{' '}
            <Link href="/editor">{t.gallery.missingShapeLink}</Link>.
          </p>
        </div>
      </main>
    </div>
  );
}
