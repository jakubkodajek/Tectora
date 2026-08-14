'use client';

import Link from 'next/link';
import dynamic from 'next/dynamic';
import { Suspense, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useSearchParams } from 'next/navigation';
import { DormerIcon, DrawIcon, ExportIcon, KeyboardIcon, PitchIcon, PlayIcon, PointsIcon, ShareIcon, TectoraMark } from '@/components/icons';
import { Alert, Badge, Button, Field, Input, Segmented, Stepper, Textarea } from '@/components/ui';
import {
  computeOutcome,
  EMPTY,
  RoofCanvas,
  type CanvasState,
  type Point,
  type Tool,
} from '@/components/editor/roof-canvas';
/*
 * Three.js and react-three-fiber are about 250 kB, and most of the time in
 * this editor is spent in 2D. Loading the renderer only when someone actually
 * switches to 3D takes that off the first paint — which is the paint a roofer
 * waits for on a phone at the far end of a building.
 */
const Roof3D = dynamic(
  () => import('@/components/editor/roof-3d').then((m) => m.Roof3D),
  {
    // The 3D view is client-only anyway: it needs a canvas and a GPU.
    ssr: false,
    loading: () => <ViewLoading />,
  },
);
import type { ModelInput } from '@/lib/roof-model';
import { footprintFor } from '@/lib/template-footprint';
import { PreciseEntry } from '@/components/editor/precise-entry';
import { useHistory } from '@/lib/use-history';
import { useLiveProject } from '@/lib/use-live-project';
import { fill, useI18n } from '@/lib/i18n';
import { BuildingStrip } from '@/components/editor/building-strip';
import { ONE_BUILDING, toCanvasState, useBuildings, type BuildingsState } from '@/lib/use-buildings';
import { revertGables, gableEdges } from '@/lib/edit-geometry';
import { SaveStatus } from '@/components/editor/save-status';
import { SharePanel } from '@/components/editor/share-panel';
import { BrokenRidgeArt, MessageScreen } from '@/components/message-screen';
import {
  ShortcutsDialog,
  useShortcuts,
  type ShortcutAction,
} from '@/components/editor/shortcuts';
import { LocationInput } from '@/components/location-input';
import { useProject } from '@/lib/use-project';
import {
  EMPTY_BUILDING,
  isImplemented,
  projectEditorPath,
  PROJECT_QUERY_PARAM,
} from '@tectora/core';

// The tool ids are keys; the labels come from the dictionary at render time.
const TOOLS = [
  { id: 'draw', Icon: DrawIcon },
  { id: 'points', Icon: PointsIcon },
  { id: 'edges', Icon: PitchIcon },
  { id: 'pitch', Icon: DormerIcon },
] as const;

const LEGEND_COLORS = [
  ['ridge', 'var(--ridge)'],
  ['hip', 'var(--hip)'],
  ['valley', 'var(--valley)'],
  ['eave', 'var(--eave)'],
  ['gable', 'var(--gable)'],
] as const;



/** Shown for the moment the 3D renderer is on its way over the network. */
function ViewLoading() {
  return (
    <div
      style={{
        position: 'absolute',
        inset: 0,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        background: 'var(--canvas)',
      }}
    >
      <div className="skeleton" style={{ width: '70%', height: '60%', borderRadius: 14 }} />
    </div>
  );
}

export default function EditorPage() {
  return (
    <Suspense>
      <EditorShell />
    </Suspense>
  );
}

function EditorShell() {
  const { t, n: fmt, time } = useI18n();
  const params = useSearchParams();
  const projectId = params.get(PROJECT_QUERY_PARAM);
  const { meta, setMeta, loadedAll, loading, loadError, save, queue, writeNow } =
    useProject(projectId, t.common.untitled);

  const history = useHistory<BuildingsState>(ONE_BUILDING);
  const project = useBuildings(history);

  // The canvas edits one building at a time; the rest are context.
  const state = useMemo(
    () => toCanvasState(project.buildings[project.active]),
    [project.buildings, project.active],
  );
  const setState = (next: CanvasState, commit = true) =>
    project.updateActive(
      {
        points: next.points,
        edgeTypes: [...next.edgeTypes],
        // Carried, not derived. Dropping it here and recomputing it from the
        // point count downstream is what made the third click close the
        // outline, so a footprint could never have a fourth corner.
        closed: next.closed,
        edgePitches: next.edgePitches,
        dormers: next.dormers,
      },
      commit,
    );
  const [gableNotice, setGableNotice] = useState<string | null>(null);
  const [sharing, setSharing] = useState(false);
  const [exporting, setExporting] = useState(false);
  const live = useLiveProject(projectId);
  const [tool, setTool] = useState<Tool>('draw');

  const [snap, setSnap] = useState(true);
  const [cursor, setCursor] = useState<Point | null>(null);
  const [view, setView] = useState<'2d' | '3d'>('2d');
  const [showShortcuts, setShowShortcuts] = useState(false);


  /*
   * Arriving from the gallery with a template in the query.
   *
   * "Edit the shape" promised that nothing would be lost, and until now
   * nothing arrived at all — the editor opened empty. It seeds the outline,
   * the edge types and the pitch, once, and only for a project that does not
   * exist yet; a saved project brings its own geometry a few lines below.
   */
  const seeded = useRef(false);
  useEffect(() => {
    if (projectId || seeded.current) return;
    const shape = params.get('shape');
    if (!shape || !isImplemented(shape)) return;

    const lengthM = Number(params.get('l'));
    const widthM = Number(params.get('w'));
    const pitchDeg = Number(params.get('p'));
    const seed = footprintFor(shape, lengthM, widthM);
    if (!seed || !Number.isFinite(pitchDeg)) return;

    seeded.current = true;
    history.reset({
      buildings: [
        {
          ...project.buildings[0],
          points: seed.points,
          edgeTypes: seed.edgeTypes,
          pitchDeg,
        },
      ],
      active: 0,
    });

    // history and the buildings are the thing being set; re-running on them
    // would undo the user's first edit.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [projectId, params]);

  /*
   * A project the autosave has just created has an id, and the URL does not.
   * Reload — or share the address — and the editor opens a blank one, and the
   * next stroke creates a THIRD project. `replaceState` rather than a router
   * push: this is the same project either way, so it should not become a
   * separate entry in the back button.
   */
  useEffect(() => {
    if (!meta.id || projectId === meta.id) return;
    window.history.replaceState(null, '', projectEditorPath(meta.id));
  }, [meta.id, projectId]);

  // A loaded project overwrites the canvas exactly once, when it arrives.
  // `reset` rather than `commit`: undo must not walk back into the project
  // that happened to be open before this one.
  useEffect(() => {
    if (!loadedAll) return;
    history.reset({ buildings: loadedAll, active: 0 });

    // history is stable; re-running on it would reset on every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [loadedAll]);

  // The keys. `zoomFit` is missing on purpose — the zoom belongs to the
  // canvas, which listens for its own key where that state lives.
  const runShortcut = useCallback(
    (action: ShortcutAction) => {
      switch (action) {
        case 'undo':
          history.undo();
          break;
        case 'redo':
          history.redo();
          break;
        case 'draw':
          setTool('draw');
          break;
        case 'points':
          setTool('points');
          break;
        case 'edges':
          setTool('edges');
          break;
        case 'facePitch':
          setTool('pitch');
          break;
        case 'save':
          void writeNow();
          break;
        case 'toggle3d':
          setView((v) => (v === '2d' ? '3d' : '2d'));
          break;
        case 'help':
          setShowShortcuts((v) => !v);
          break;
        default:
          break;
      }
    },
    [history, writeNow],
  );
  useShortcuts(runShortcut);

  /*
   * The calculation runs continuously — the engine is plain TypeScript, so an
   * ordinary roof takes single-digit milliseconds.
   *
   * The active building's result comes from the project totals, which have
   * just measured every building including this one. Measuring it a second
   * time here meant a full skeleton twice per pointer move while dragging a
   * point, and the two could in principle disagree.
   */
  const activeBuilding = project.buildings[project.active];
  const totals = project.totals;
  const outcome = useMemo((): ReturnType<typeof computeOutcome> => {
    const own = totals.each[project.active];
    if (own === undefined) return computeOutcome(state, activeBuilding.pitchDeg);
    if (own.ok === null) return null;
    return own.ok ? { ok: true, measures: own.measures } : { ok: false, reason: own.reason };
  }, [totals.each, project.active, state, activeBuilding.pitchDeg]);
  const m = outcome?.ok ? outcome.measures : null;

  /*
   * The 3D view shows the whole project, not the building being drawn — a
   * garage that disappears when you click the house is not a preview of
   * anything. Buildings that do not compute are left out; the warning about
   * them is elsewhere on this screen.
   */
  const model3d = useMemo(
    (): ModelInput[] =>
      project.buildings.flatMap((b, i) => {
        const outcome = totals.each[i];
        return outcome?.ok
          ? [{
              measures: outcome.measures,
              footprint: b.points,
              wallHeightM: b.wallHeightM,
              eaveHeightM: b.eaveHeightM,
            }]
          : [];
      }),
    [project.buildings, totals.each],
  );

  /*
   * A gable is only valid at the end of a wing. Move a point and it may stop
   * being one, and then nothing computes at all. Rather than leave the user
   * staring at an error, the gables go back to eaves and a note says so — the
   * roof is worth more than the gable setting, and both are one Ctrl+Z away.
   */
  useEffect(() => {
    if (outcome?.ok !== false) return;
    if (outcome.reason !== 'gable') return;
    const affected = gableEdges(state);
    if (affected.length === 0) return;

    setState(revertGables(state) as CanvasState);
    setGableNotice(
      affected.length === 1
        ? t.editor.gableReverted
        : fill(t.editor.gablesReverted, { n: affected.length }),
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [outcome, state]);

  // Every change queues a save; the geometry is only written once it settles.
  // Nothing is queued while the project is still arriving, or the freshly
  // loaded state would be written straight back.
  useEffect(() => {
    if (loading || project.buildings.every((b) => b.points.length === 0)) return;
    queue(project.buildings, totals);
  }, [project.buildings, totals, loading, queue]);

  // The panel always shows the project, not the building being edited — a
  // roofer orders material for the whole job.
  const rows: [string, string][] =
    totals.roofAreaM2 > 0
      ? [
          [t.results.roofArea, `${fmt(totals.roofAreaM2)} ${t.units.squareMetres}`],
          [t.results.planArea, `${fmt(totals.planAreaM2)} ${t.units.squareMetres}`],
          [t.results.ridge, `${fmt(totals.ridgeM)} ${t.units.metres}`],
          [t.results.hips, `${totals.hipCount} ${t.units.pieces} / ${fmt(totals.hipM)} ${t.units.metres}`],
          [t.results.valleys, `${totals.valleyCount} ${t.units.pieces} / ${fmt(totals.valleyM)} ${t.units.metres}`],
          [t.results.eaves, `${fmt(totals.eavesM)} ${t.units.metres}`],
          [t.results.rakes, `${fmt(totals.rakeM)} ${t.units.metres}`],
          [t.results.apexHeight, `${fmt(totals.apexHeightM)} ${t.units.metres}`],
          ...(totals.occludedM2 > 0.005
            ? ([[t.results.occluded, `${fmt(totals.occludedM2)} ${t.units.squareMetres}`]] as [string, string][])
            : []),
        ]
      : [];

  /*
   * A project that would not open is not a blank canvas.
   *
   * The error used to be collected and then ignored: the editor rendered its
   * default empty building, and the first stroke autosaved as a NEW project
   * while the one the roofer asked for sat untouched behind whatever went
   * wrong. Saying so, and offering the way back, is the whole fix — the hook
   * refuses to write in this state regardless.
   */
  if (loadError) {
    return (
      <MessageScreen
        art={<BrokenRidgeArt />}
        title={t.editor.cannotOpen}
        body={t.server[loadError]}
        actions={
          <Link href="/" className="btn btn-primary" style={{ textDecoration: 'none' }}>
            {t.notFound.toLibrary}
          </Link>
        }
      />
    );
  }

  return (
    <div style={{ height: '100dvh', display: 'flex', flexDirection: 'column' }}>
      <header
        style={{
          height: 60, flex: 'none', display: 'flex', alignItems: 'center', gap: 12,
          padding: '0 18px', background: 'var(--surface)', borderBottom: '1px solid var(--line)',
        }}
      >
        <Link href="/" className="btn btn-ghost" style={{ textDecoration: 'none', minHeight: 44 }}>
          <svg width="17" height="17" viewBox="0 0 24 24" fill="none" aria-hidden>
            <path d="M15 5l-7 7 7 7" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
          {t.common.back}
        </Link>
        <div style={{ width: 1, height: 22, background: 'var(--line)' }} />
        <span style={{ color: 'var(--accent)', display: 'flex' }}><TectoraMark size={20} /></span>
        <input
          value={meta.name}
          onChange={(e) => setMeta((v) => ({ ...v, name: e.target.value }))}
          placeholder={t.common.untitled}
          aria-label={t.editor.name}
          style={{
            fontSize: 17, fontWeight: 600, color: 'var(--ink)', background: 'transparent',
            border: '1px solid transparent', borderRadius: 8, padding: '4px 8px',
            minWidth: 160, font: 'inherit',
          }}
          onFocus={(e) => { e.currentTarget.style.borderColor = 'var(--line)'; }}
          onBlur={(e) => { e.currentTarget.style.borderColor = 'transparent'; }}
        />
        <SaveStatus state={save} />
        <div style={{ flex: 1 }} />
        <Button variant="ghost" onClick={() => void writeNow()} disabled={save.kind === 'saving'}>
          {t.common.save}
        </Button>
        <Button variant="ghost" onClick={() => setSharing((v) => !v)}>
          <ShareIcon size={18} />{t.common.share}
        </Button>
        <div style={{ position: 'relative' }}>
          <Button
            variant="secondary"
            disabled={!meta.id}
            title={meta.id ? undefined : t.editor.saveFirst}
            onClick={() => setExporting((v) => !v)}
          >
            <ExportIcon size={18} />{t.common.export}
          </Button>
          {exporting && meta.id ? (
            <div
              className="menu"
              role="menu"
              style={{ position: 'absolute', right: 0, top: 44, width: 230, zIndex: 40 }}
            >
              {[
                ['pdf', t.editor.exportPdf],
                ['xlsx', t.editor.exportXlsx],
                ['csv', t.editor.exportCsv],
                ['svg', t.editor.exportSvg],
                ['tectora', t.editor.exportProject],
              ].map(([f, label]) => (
                <a
                  key={f}
                  className="menu-item"
                  role="menuitem"
                  href={`/api/projects/${meta.id}/export?format=${f}`}
                  onClick={() => setExporting(false)}
                >
                  {label}
                </a>
              ))}
            </div>
          ) : null}
        </div>
      </header>

      <div
        style={{
          height: 60, flex: 'none', display: 'flex', alignItems: 'center', gap: 8,
          padding: '0 18px', background: 'var(--surface)', borderBottom: '1px solid var(--line)',
        }}
      >
        {TOOLS.map(({ id, Icon }) => (
          <button
            key={id}
            type="button"
            aria-pressed={tool === id}
            onClick={() => setTool(id)}
            className="btn"
            style={{
              border: '1px solid',
              borderColor: tool === id ? 'var(--accent)' : 'var(--line)',
              background: tool === id ? 'var(--accentSoft)' : 'var(--surface)',
              color: tool === id ? 'var(--accent)' : 'var(--ink)',
            }}
          >
            <Icon size={20} />
            {id === 'draw'
              ? t.editor.toolDraw
              : id === 'points'
                ? t.editor.toolPoints
                : id === 'edges'
                  ? t.editor.toolEdges
                  : t.editor.toolPitch}
          </button>
        ))}
        <Button variant="ghost" onClick={() => setState(EMPTY)} disabled={state.points.length === 0}>
          {t.editor.clear}
        </Button>

        <div style={{ width: 1, height: 22, background: 'var(--line)', margin: '0 4px' }} />

        <Button
          variant="ghost"
          onClick={history.undo}
          disabled={!history.canUndo}
          title={t.editor.undoTitle}
        >
          ↶ {t.editor.undo}
        </Button>
        <Button
          variant="ghost"
          onClick={history.redo}
          disabled={!history.canRedo}
          title={t.editor.redoTitle}
        >
          ↷ {t.editor.redo}
        </Button>

        <div style={{ flex: 1 }} />

        <Segmented
          label={t.editor.snapOn}
          options={[{ value: 'on', label: t.editor.snapOn }, { value: 'off', label: t.editor.snapOff }]}
          value={snap ? 'on' : 'off'}
          onChange={(v) => setSnap(v === 'on')}
        />
        <Segmented
          label={t.editor.view2d + " / " + t.editor.view3d}
          options={[{ value: '2d', label: '2D' }, { value: '3d', label: '3D' }]}
          value={view}
          onChange={setView}
        />
        <Button variant="primary" disabled={!state.closed}>
          <PlayIcon />
          {m ? t.editor.recalculated : t.editor.calculate}
        </Button>
        {/* A shortcut nobody can find is a shortcut nobody uses. */}
        <button
          type="button"
          onClick={() => setShowShortcuts(true)}
          title={`${t.shortcuts.title} — ${t.shortcuts.hint}`}
          aria-label={t.shortcuts.title}
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            justifyContent: 'center',
            width: 34,
            height: 34,
            flex: 'none',
            border: '1px solid var(--line)',
            borderRadius: 8,
            background: 'var(--surface)',
            color: 'var(--ink3)',
            cursor: 'pointer',
          }}
        >
          <KeyboardIcon />
        </button>
      </div>

      {showShortcuts ? (
        <ShortcutsDialog onClose={() => setShowShortcuts(false)} />
      ) : null}

      {sharing ? (
        <SharePanel projectId={meta.id} onClose={() => setSharing(false)} />
      ) : null}

      <BuildingStrip
        buildings={project.buildings}
        active={project.active}
        outcomes={totals.each}
        onSelect={project.setActive}
        onAdd={project.add}
        onRemove={project.remove}
        onRename={project.rename}
      />

      <div style={{ flex: 1, minHeight: 0, display: 'flex' }}>
        <div style={{ flex: 1, minWidth: 0, position: 'relative', background: 'var(--canvas)' }}>
          {view === '2d' ? (
            <RoofCanvas
              state={state}
              onChange={(next, commit) => setState(next, commit !== false)}
              tool={tool}
              pitchDeg={activeBuilding.pitchDeg}
              outcome={outcome}
              snap={snap}
              onCursor={setCursor}
              others={project.buildings.filter((_, i) => i !== project.active)}
            />
          ) : (
            <Roof3D
              buildings={model3d}
              projectName={meta.name}
              lat={meta.lat ?? null}
              lon={meta.lon ?? null}
            />
          )}

          {view === '2d' && state.points.length === 0 ? (
            <div
              style={{
                position: 'absolute', inset: 0, display: 'flex', alignItems: 'center',
                justifyContent: 'center', pointerEvents: 'none',
              }}
            >
              <div style={{ textAlign: 'center', maxWidth: 420 }}>
                <span style={{ color: 'var(--ink3)', display: 'inline-flex' }}><DrawIcon size={40} /></span>
                <h2 style={{ margin: '14px 0 0', fontSize: 20, fontWeight: 600, color: 'var(--ink)' }}>
                  {t.editor.drawTitle}
                </h2>
                <p style={{ margin: '8px 0 0', fontSize: 16, color: 'var(--ink2)', lineHeight: 1.5 }}>
                  {t.editor.drawBody}
                </p>
              </div>
            </div>
          ) : null}

          {live.change ? (
            <div
              role="status"
              style={{
                position: 'absolute', left: '50%', top: 16, transform: 'translateX(-50%)',
                zIndex: 35, maxWidth: 440,
              }}
            >
              <Alert
                tone="info"
                title={
                  live.change.viaMcp
                    ? t.live.changedByAi
                    : t.live.changedElsewhere
                }
              >
                {t.live.body}
                <div style={{ display: 'flex', gap: 8, marginTop: 10 }}>
                  <Button
                    variant="primary"
                    onClick={() => {
                      live.dismiss();
                      window.location.reload();
                    }}
                  >
                    {t.live.reload}
                  </Button>
                  <Button variant="ghost" onClick={live.dismiss}>
                    {t.live.keep}
                  </Button>
                </div>
              </Alert>
            </div>
          ) : null}

          {totals.failed.length > 0 ? (
            <div
              role="status"
              style={{
                position: 'absolute', left: 16, top: 16, zIndex: 25, maxWidth: 380,
              }}
            >
              <Alert tone="warn" title={t.editor.buildingNotCounted}>
                {fill(t.editor.buildingNotCountedBody, {
                  names: totals.failed
                    .map(
                      (i) =>
                        project.buildings[i].name?.trim() ||
                        fill(t.editor.buildingN, { n: i + 1 }),
                    )
                    .join(', '),
                })}
              </Alert>
            </div>
          ) : null}

          {gableNotice ? (
            <div
              role="status"
              style={{
                position: 'absolute', left: '50%', top: 16, transform: 'translateX(-50%)',
                zIndex: 30, maxWidth: 420,
              }}
            >
              <Alert tone="warn" title={gableNotice}>
                <button
                  type="button"
                  className="btn btn-ghost"
                  style={{ marginTop: 6 }}
                  onClick={() => setGableNotice(null)}
                >
                  {t.common.understood}
                </button>
              </Alert>
            </div>
          ) : null}

          {state.closed ? (
            <div className="popover" style={{ position: 'absolute', left: 16, bottom: 16, padding: '12px 14px' }}>
              <div className="section-label" style={{ marginBottom: 10 }}>{t.legend.title}</div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
                {LEGEND_COLORS.map(([key, color]) => (
                  <div key={key} style={{ display: 'flex', alignItems: 'center', gap: 9 }}>
                    <span style={{ width: 20, height: 4, borderRadius: 2, background: color }} aria-hidden />
                    <span style={{ fontSize: 14, color: 'var(--ink2)' }}>{t.legend[key]}</span>
                  </div>
                ))}
              </div>
            </div>
          ) : null}
        </div>

        <aside
          style={{
            width: 320, flex: 'none', background: 'var(--surface)',
            borderLeft: '1px solid var(--line)', overflowY: 'auto', padding: 18,
            display: 'flex', flexDirection: 'column', gap: 22,
          }}
        >
          <section>
            <h2 className="section-label">{t.editor.projectSection}</h2>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
              <Field label={t.editor.name}>
                <Input
                  placeholder={t.editor.namePlaceholder}
                  value={meta.name}
                  onChange={(e) => setMeta((v) => ({ ...v, name: e.target.value }))}
                />
              </Field>
              <Field label={t.editor.location}>
                <LocationInput
                  value={meta.location}
                  onChange={(v) => setMeta((m) => ({ ...m, location: v }))}
                  onPick={(p) => setMeta((m) => ({ ...m, location: p.name, lat: p.lat, lon: p.lon }))}
                />
              </Field>
              <Field label={t.editor.note}>
                <Textarea
                  placeholder={t.editor.notePlaceholder}
                  value={meta.note}
                  onChange={(e) => setMeta((v) => ({ ...v, note: e.target.value }))}
                />
              </Field>
            </div>
          </section>

          <section>
            <h2 className="section-label">{t.editor.preciseSection}</h2>
            <PreciseEntry
              state={state}
              onChange={(next) => setState(next as CanvasState)}
              disabled={state.closed}
            />
          </section>

          <section>
            <h2 className="section-label">{t.editor.paramsSection}</h2>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
              <Field label={t.editor.pitch}>
                <Stepper
                  label={t.editor.pitchDegrees}
                  value={activeBuilding.pitchDeg}
                  onChange={(v) => project.updateActive({ pitchDeg: v })}
                />
              </Field>
              <Field label={t.editor.wallHeight}>
                <Stepper
                  label={t.editor.wallHeightMetres}
                  value={activeBuilding.wallHeightM}
                  onChange={(v) => project.updateActive({ wallHeightM: v })}
                  min={1}
                  max={12}
                  step={0.5}
                />
              </Field>
              <Field label={t.editor.buildingHeight} hint={t.editor.buildingHeightHint}>
                <Stepper
                  label={t.editor.buildingHeightMetres}
                  value={activeBuilding.eaveHeightM}
                  onChange={(v) => project.updateActive({ eaveHeightM: v })}
                  min={0}
                  max={50}
                  step={0.5}
                />
              </Field>
              <Field label={t.editor.roofType}>
                <div><Badge tone={m ? 'accent' : 'neutral'}>{roofLabel(state, m !== null, t)}</Badge></div>
              </Field>
            </div>
          </section>

          <section>
            <h2 className="section-label">{t.editor.resultsSection}</h2>
            {!state.closed ? (
              <Alert tone="info" title={t.editor.nothingToCompute}>
                {t.editor.nothingToComputeBody}
              </Alert>
            ) : outcome && !outcome.ok ? (
              <Alert tone="warn" title={t.editor.cannotComputeShape}>
                {t.errors[outcome.reason]}
              </Alert>
            ) : (
              <dl style={{ margin: 0, display: 'flex', flexDirection: 'column', gap: 2 }}>
                {rows.map(([label, value], i) => (
                  <div
                    key={label}
                    style={{
                      display: 'flex', justifyContent: 'space-between', alignItems: 'baseline',
                      gap: 12, padding: '10px 2px',
                      borderTop: i === 0 ? 'none' : '1px solid var(--line2)',
                    }}
                  >
                    <dt style={{ fontSize: 15, color: 'var(--ink2)' }}>{label}</dt>
                    <dd className="num" style={{ margin: 0, fontSize: 16, fontWeight: 600, color: 'var(--ink)' }}>
                      {value}
                    </dd>
                  </div>
                ))}
              </dl>
            )}
          </section>
        </aside>
      </div>

      <footer
        style={{
          height: 38, flex: 'none', display: 'flex', alignItems: 'center', gap: 18,
          padding: '0 18px', background: 'var(--surface)', borderTop: '1px solid var(--line)',
          fontSize: 14, color: 'var(--ink3)',
        }}
      >
        <span className="num">
          {cursor ? `Kurzor X: ${fmt(cursor[0])} m  Y: ${fmt(cursor[1])} ${t.units.metres}` : t.editor.cursor}
        </span>
        <span>{t.editor.units}</span>
        <div style={{ flex: 1 }} />
        <span>{state.closed ? t.editor.outlineClosed : fill(t.editor.points, { n: state.points.length })}</span>
      </footer>
    </div>
  );
}

/** The roof type badge. Takes the dictionary rather than reaching for one. */
function roofLabel(
  state: CanvasState,
  computed: boolean,
  t: ReturnType<typeof useI18n>['t'],
): string {
  if (!computed) return '—';
  const gables = state.edgeTypes.filter((kind) => kind === 'gable').length;
  if (state.points.length === 4) {
    if (gables === 0) return t.editor.typeHip;
    if (gables === 2) return t.editor.typeGable;
    if (gables === 1) return t.editor.typeHalfHip;
  }
  return gables > 0 ? t.editor.typeGeneralGables : t.editor.typeGeneral;
}
