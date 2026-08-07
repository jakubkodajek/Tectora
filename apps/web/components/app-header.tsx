'use client';

import Link from 'next/link';
import { TectoraMark } from '@/components/icons';
import { useI18n } from '@/lib/i18n';

/** Shared application header — brand on the left, actions on the right. */
export function AppHeader({ right }: { right?: React.ReactNode }) {
  const { t } = useI18n();
  return (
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
      <Link
        href="/"
        aria-label={t.common.home}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 10,
          color: 'var(--accent)',
          textDecoration: 'none',
        }}
      >
        <TectoraMark size={24} />
        <span
          style={{
            fontFamily: 'var(--font-brand), sans-serif',
            fontWeight: 600,
            fontSize: 17,
            letterSpacing: '.08em',
            color: 'var(--ink)',
          }}
        >
          TECTORA
        </span>
      </Link>
      <div style={{ flex: 1 }} />
      {right}
    </header>
  );
}
