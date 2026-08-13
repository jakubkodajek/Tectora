'use client';

import Link from 'next/link';
import { useMemo, useState } from 'react';
import { AppHeader } from '@/components/app-header';
import { ProjectCard, ProjectCardSkeleton } from '@/components/project-card';
import { SearchIcon, TectoraMark } from '@/components/icons';
import { Segmented } from '@/components/ui';
import { useI18n } from '@/lib/i18n';
import type { Project } from '@/lib/demo-data';

type Scope = 'all' | 'me' | 'org' | 'shared';

const SCOPE_VALUES = ['all', 'me', 'org', 'shared'] as const;

/** Screens 02 (library), 03 (empty state) and 30 (skeletons). */
export function LibraryView({ all }: { all: Project[] }) {
  const { t } = useI18n();
  const [query, setQuery] = useState('');
  const [scope, setScope] = useState<Scope>('all');
  const [loading] = useState(false);

  const projects = useMemo(() => {
    const q = query.trim().toLocaleLowerCase('cs');
    return all.filter((p) => {
      if (scope !== 'all' && p.owner !== scope) return false;
      if (!q) return true;
      return (
        p.name.toLocaleLowerCase('cs').includes(q) ||
        (p.location ?? '').toLocaleLowerCase('cs').includes(q)
      );
    });
  }, [all, query, scope]);

  return (
    <div style={{ minHeight: '100dvh', display: 'flex', flexDirection: 'column' }}>
      <AppHeader
        right={
          <Link href="/settings" className="btn btn-ghost" style={{ textDecoration: 'none' }}>
            {t.settings.title}
          </Link>
        }
      />

      <main id="main" style={{ flex: 1, padding: '32px 28px 56px' }}>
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
            {t.library.title}
          </h1>
          <p style={{ margin: '8px 0 24px', fontSize: 17, color: 'var(--ink2)' }}>
            {t.library.subtitle}
          </p>

          <div
            style={{
              display: 'flex',
              gap: 12,
              alignItems: 'center',
              flexWrap: 'wrap',
              marginBottom: 24,
            }}
          >
            <Link href="/new" className="btn btn-primary" style={{ textDecoration: 'none' }}>
              {t.library.newProject}
            </Link>

            <div style={{ position: 'relative', flex: '1 1 260px', maxWidth: 360 }}>
              <span
                style={{
                  position: 'absolute',
                  left: 12,
                  top: '50%',
                  transform: 'translateY(-50%)',
                  color: 'var(--ink3)',
                  display: 'flex',
                }}
              >
                <SearchIcon />
              </span>
              <input
                className="input"
                style={{ paddingLeft: 38 }}
                type="search"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={t.library.search}
                aria-label={t.library.search}
              />
            </div>

            <Segmented
              label={t.library.scopeFilter}
              options={SCOPE_VALUES.map((v) => ({
              value: v,
              label:
                v === 'all'
                  ? t.library.scopeAll
                  : v === 'me'
                    ? t.library.scopeMine
                    : v === 'org'
                      ? t.library.scopeOrg
                      : t.library.scopeShared,
            }))}
              value={scope}
              onChange={setScope}
            />
          </div>

          {loading ? (
            <CardGrid>
              {Array.from({ length: 6 }, (_, i) => (
                <ProjectCardSkeleton key={i} />
              ))}
            </CardGrid>
          ) : projects.length === 0 ? (
            <EmptyState hasQuery={query.trim().length > 0 || scope !== 'all'} />
          ) : (
            <CardGrid>
              {projects.map((p) => (
                <ProjectCard key={p.id} project={p} />
              ))}
            </CardGrid>
          )}
        </div>
      </main>
    </div>
  );
}

function CardGrid({ children }: { children: React.ReactNode }) {
  return (
    <div
      style={{
        display: 'grid',
        gridTemplateColumns: 'repeat(auto-fill, minmax(250px, 1fr))',
        gap: 18,
      }}
    >
      {children}
    </div>
  );
}

/** Screen 03 — both first run and an empty search result. */
function EmptyState({ hasQuery }: { hasQuery: boolean }) {
  const { t } = useI18n();
  return (
    <div
      style={{
        border: '1px dashed var(--line)',
        borderRadius: 14,
        background: 'var(--surface)',
        padding: '64px 32px',
        textAlign: 'center',
      }}
    >
      <span style={{ color: 'var(--ink3)', display: 'inline-flex' }}>
        <TectoraMark size={44} />
      </span>
      <h2 style={{ margin: '20px 0 0', fontSize: 21, fontWeight: 600, color: 'var(--ink)' }}>
        {hasQuery ? t.library.noMatch : t.library.emptyTitle}
      </h2>
      <p
        style={{
          margin: '8px auto 24px',
          fontSize: 17,
          color: 'var(--ink2)',
          maxWidth: 420,
          lineHeight: 1.5,
        }}
      >
        {hasQuery ? t.library.noMatchBody : t.library.emptyBody}
      </p>
      {!hasQuery ? (
        <Link href="/new" className="btn btn-primary" style={{ textDecoration: 'none' }}>
          {t.library.newProject}
        </Link>
      ) : null}
    </div>
  );
}
