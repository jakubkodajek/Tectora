'use client';

import Link from 'next/link';
import { useEffect, useRef, useState, useTransition } from 'react';
import { useRouter } from 'next/navigation';
import { ConfirmDialog, RenameDialog } from '@/components/dialogs';
import {
  deleteProjectAction,
  duplicateProjectAction,
  renameProjectAction,
} from '@/lib/actions';
import { FootprintPreview } from '@/components/footprint-preview';
import { MoreIcon } from '@/components/icons';
import type { Project } from '@/lib/demo-data';
import { fill, useI18n } from '@/lib/i18n';
import type { ServerErrorCode } from '@/lib/server-errors';
import { projectEditorPath } from '@tectora/core';

/** Project card including the "⋮" context menu (screen 02 in the design). */
export function ProjectCard({ project }: { project: Project }) {
  const { t, n, d } = useI18n();
  const router = useRouter();
  const [menuOpen, setMenuOpen] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [error, setError] = useState<ServerErrorCode | null>(null);
  const [busy, run] = useTransition();
  const wrapRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (!wrapRef.current?.contains(e.target as Node)) setMenuOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [menuOpen]);

  const meta = [project.location, d(project.updatedAt)]
    .filter(Boolean)
    .join(' · ');

  return (
    <div ref={wrapRef} style={{ position: 'relative' }}>
      <Link
        href={projectEditorPath(project.id)}
        style={{
          display: 'block',
          border: '1px solid var(--line)',
          borderRadius: 12,
          overflow: 'hidden',
          boxShadow: 'var(--shadow1)',
          background: 'var(--surface)',
          textDecoration: 'none',
          color: 'inherit',
        }}
      >
        <div style={{ height: 120, background: 'var(--canvas)', borderBottom: '1px solid var(--line2)' }}>
          <FootprintPreview footprints={project.footprints} />
        </div>
        <div style={{ padding: '13px 15px' }}>
          <div style={{ fontSize: 16, fontWeight: 600, color: 'var(--ink)' }}>
            {project.name}
          </div>
          <div style={{ fontSize: 14, color: 'var(--ink3)', marginTop: 2 }}>{meta}</div>
          <div
            className="num"
            style={{ fontSize: 22, fontWeight: 700, color: 'var(--ink)', marginTop: 8 }}
          >
            {project.areaM2 === null ? '—' : `${n(project.areaM2)} ${t.units.squareMetres}`}
          </div>
        </div>
      </Link>

      <button
        type="button"
        onClick={() => setMenuOpen((v) => !v)}
        aria-label={fill(t.library.moreActions, { name: project.name })}
        aria-expanded={menuOpen}
        style={{
          position: 'absolute',
          top: 8,
          right: 8,
          width: 36,
          height: 36,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          borderRadius: 8,
          background: 'var(--surface)',
          border: '1px solid var(--line)',
          color: 'var(--ink2)',
        }}
      >
        <MoreIcon />
      </button>

      {menuOpen ? (
        <div
          className="menu"
          role="menu"
          style={{ position: 'absolute', top: 48, right: 8, width: 230, zIndex: 20 }}
        >
          <Link href={projectEditorPath(project.id)} className="menu-item" role="menuitem">
            {t.common.open}
          </Link>
          <button
            className="menu-item"
            role="menuitem"
            type="button"
            disabled={busy}
            onClick={() => {
              setMenuOpen(false);
              setRenaming(true);
            }}
          >
            {t.common.rename}
          </button>
          <button
            className="menu-item"
            role="menuitem"
            type="button"
            disabled={busy}
            onClick={() => {
              setMenuOpen(false);
              run(async () => {
                const r = await duplicateProjectAction(
                  project.id,
                  fill(t.library.copyName, { name: project.name }),
                );
                if (!r.ok) setError(r.error);
                else router.refresh();
              });
            }}
          >
            Duplikovat
          </button>
          <div className="menu-sep" />
          <button
            className="menu-item menu-item-danger"
            role="menuitem"
            type="button"
            disabled={busy}
            onClick={() => {
              setMenuOpen(false);
              setConfirmDelete(true);
            }}
          >
            Smazat
          </button>
        </div>
      ) : null}

      {renaming ? (
        <RenameDialog
          current={project.name}
          onCancel={() => setRenaming(false)}
          onConfirm={(name) => {
            setRenaming(false);
            run(async () => {
              const r = await renameProjectAction(project.id, name);
              if (!r.ok) setError(r.error);
              else router.refresh();
            });
          }}
        />
      ) : null}

      {confirmDelete ? (
        <ConfirmDialog
          title={fill(t.library.confirmDeleteTitle, { name: project.name })}
          body={t.library.confirmDeleteBody}
          confirmLabel="Smazat"
          onCancel={() => setConfirmDelete(false)}
          onConfirm={() => {
            setConfirmDelete(false);
            run(async () => {
              const r = await deleteProjectAction(project.id);
              if (!r.ok) setError(r.error);
              else router.refresh();
            });
          }}
        />
      ) : null}

      {error ? (
        <div
          role="alert"
          style={{
            position: 'absolute', left: 8, right: 8, bottom: 8, zIndex: 30,
            padding: '8px 10px', borderRadius: 8, fontSize: 13,
            background: 'var(--dangerSoft)', color: 'var(--danger)',
          }}
          onClick={() => setError(null)}
        >
          {t.server[error]}
        </div>
      ) : null}
    </div>
  );
}

/** Card skeleton — shown instead of a spinner (screen 30). */
export function ProjectCardSkeleton() {
  return (
    <div
      style={{
        border: '1px solid var(--line)',
        borderRadius: 12,
        overflow: 'hidden',
        background: 'var(--surface)',
      }}
    >
      <div className="skeleton" style={{ height: 120, borderRadius: 0 }} />
      <div style={{ padding: '13px 15px', display: 'flex', flexDirection: 'column', gap: 8 }}>
        <div className="skeleton" style={{ height: 16, width: '62%' }} />
        <div className="skeleton" style={{ height: 13, width: '44%' }} />
        <div className="skeleton" style={{ height: 22, width: '38%', marginTop: 4 }} />
      </div>
    </div>
  );
}
