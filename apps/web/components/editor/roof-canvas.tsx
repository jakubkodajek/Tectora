'use client';

import { useCallback, useMemo, useRef, useState } from 'react';
import {
  DORMER_KINDS,
  EMPTY_BUILDING,
  measureBuilding,
  type Dormer,
  type DormerKind,
  type EdgeType,
  type RoofMeasures,
} from '@tectora/core';
import { explainEngineError, type EngineErrorKind } from '@/lib/engine-errors';
import { setEdgeLength, type Outline } from '@/lib/edit-geometry';
import { fill, useI18n } from '@/lib/i18n';
import { useShortcuts } from '@/components/editor/shortcuts';
import { CloseIcon, FitIcon, MinusIcon, PlusIcon, TrashIcon } from '@/components/icons';

export type Point = [number, number];
export type Tool = 'draw' | 'points' | 'edges' | 'pitch';

/** Roof element colours come from the design and do not follow the theme. */
const COLOR = {
  ridge: 'var(--ridge)',
  hip: 'var(--hip)',
  valley: 'var(--valley)',
  rake: 'var(--gable)',
  eave: 'var(--eave)',
  gable: 'var(--gable)',
} as const;

const GRID_MINOR = 0.5; // m
const CLOSE_RADIUS_PX = 12;
const EDGE_TOL_PX = 8;
const VIEW_W = 1400;
const VIEW_H = 700;

export type CanvasState = Outline & {
  /**
   * Pitch of the roof over each edge, or null to follow the global one.
   * Same length as `points` whenever it is present.
   */
  edgePitches?: (number | null)[];
  /** Dormers standing on the roof. */
  dormers?: Dormer[];
};

export const EMPTY: CanvasState = { points: [], edgeTypes: [], closed: false };

/** The computed result, or why it cannot be computed. */
export type Outcome =
  | { ok: true; measures: RoofMeasures }
  | { ok: false; reason: EngineErrorKind }
  | null;

/**
 * Measures the building the canvas is showing.
 *
 * The measuring itself is `measureBuilding` in the engine — not repeated
 * here. There were three copies of "turn a building into quantities" (this
 * one, the engine's, and the export route's), each with its own hand-written
 * handling of per-edge pitches, and each an opportunity for the number under
 * the cursor to disagree with the number in the file. All this does is turn
 * the canvas state into the shape the engine takes, and the engine's raw
 * error into a kind the interface can look a sentence up by.
 */
export function computeOutcome(state: CanvasState, pitchDeg: number): Outcome {
  const outcome = measureBuilding({
    ...EMPTY_BUILDING,
    points: [...state.points],
    edgeTypes: [...state.edgeTypes],
    pitchDeg,
    closed: state.closed,
    ...(state.edgePitches ? { edgePitches: [...state.edgePitches] } : {}),
    ...(state.dormers ? { dormers: [...state.dormers] } : {}),
  });

  if (outcome.ok === null) return null;
  return outcome.ok
    ? { ok: true, measures: outcome.measures }
    : { ok: false, reason: explainEngineError(outcome.error).kind };
}

/** What the user has clicked and is now editing. */
type Selection =
  | { kind: 'edge'; index: number }
  | { kind: 'face'; edgeIndex: number }
  | { kind: 'length'; index: number }
  | null;

type View = { scale: number; tx: number; ty: number };

const START_VIEW: View = { scale: 34, tx: 80, ty: 620 };
const MIN_SCALE = 6;
const MAX_SCALE = 240;

export function RoofCanvas({
  state,
  onChange,
  tool,
  pitchDeg,
  outcome,
  snap,
  onCursor,
  others = [],
}: {
  state: CanvasState;
  /** `commit` false means the change continues the current undo step. */
  onChange: (next: CanvasState, commit?: boolean) => void;
  tool: Tool;
  pitchDeg: number;
  outcome: Outcome;
  snap: boolean;
  onCursor: (p: Point | null) => void;
  /**
   * The other buildings of the project, drawn dimmed. They are context, not
   * targets: without them a second building would be placed blind.
   */
  others?: readonly { points: readonly (readonly [number, number])[] }[];
}) {
  const { t, n: metres } = useI18n();
  const svgRef = useRef<SVGSVGElement>(null);
  const [hover, setHover] = useState<Point | null>(null);
  const [drag, setDrag] = useState<number | null>(null);
  const [view, setView] = useState<View>(START_VIEW);
  const [selection, setSelection] = useState<Selection>(null);
  const [lengthDraft, setLengthDraft] = useState('');

  // A drag opens one undo step on its first movement and overwrites it after.
  const dragOpened = useRef(false);
  // Panning is tracked in a ref: it changes on every mouse move and must not
  // re-render anything but the view.
  const panFrom = useRef<{ px: number; py: number; tx: number; ty: number } | null>(null);

  const toScreen = useCallback(
    ([x, y]: Point): Point => [view.tx + x * view.scale, view.ty - y * view.scale],
    [view],
  );
  const toModel = useCallback(
    ([px, py]: Point): Point => [(px - view.tx) / view.scale, (view.ty - py) / view.scale],
    [view],
  );

  const snapped = useCallback(
    (p: Point): Point =>
      snap
        ? [
            Math.round(p[0] / GRID_MINOR) * GRID_MINOR,
            Math.round(p[1] / GRID_MINOR) * GRID_MINOR,
          ]
        : [Math.round(p[0] * 1000) / 1000, Math.round(p[1] * 1000) / 1000],
    [snap],
  );

  /**
   * Pointer position in the SVG's own coordinates, not the page's.
   *
   * Uses the element's own screen transform rather than its bounding box:
   * `preserveAspectRatio="xMidYMid meet"` letterboxes the viewBox inside the
   * element, so a plain width ratio is off by the padding — and every click
   * would land beside where the user aimed.
   */
  const eventPoint = useCallback((e: { clientX: number; clientY: number }): Point => {
    const svg = svgRef.current!;
    const ctm = svg.getScreenCTM();
    if (!ctm) {
      const rect = svg.getBoundingClientRect();
      return [e.clientX - rect.left, e.clientY - rect.top];
    }
    const p = svg.createSVGPoint();
    p.x = e.clientX;
    p.y = e.clientY;
    const local = p.matrixTransform(ctm.inverse());
    return [local.x, local.y];
  }, []);

  /* ------------------------------------------------------------ hit tests */

  const hitEdge = (px: Point): number | null => {
    const n = state.points.length;
    let best: number | null = null;
    let bestD = EDGE_TOL_PX;
    for (let i = 0; i < n; i++) {
      const a = toScreen(state.points[i]);
      const b = toScreen(state.points[(i + 1) % n]);
      const d = distToSegment(px, a, b);
      if (d < bestD) {
        bestD = d;
        best = i;
      }
    }
    return best;
  };

  const measures = outcome?.ok ? outcome.measures : null;

  /** Which roof face the point falls inside, identified by its eave edge. */
  const hitFace = (px: Point): number | null => {
    if (!measures) return null;
    const model = toModel(px);
    for (const f of measures.faces) {
      if (pointInPolygon(model, f.outline as Point[])) return f.edgeIndex;
    }
    return null;
  };

  /* ---------------------------------------------------------- interaction */

  const handleClick = (e: React.MouseEvent) => {
    // A pan is a drag, not a click; without this every pan would also place a point.
    if (panFrom.current) return;
    const px = eventPoint(e);
    const model = snapped(toModel(px));

    if (tool === 'draw') {
      if (state.closed) return;
      if (state.points.length >= 3) {
        const first = toScreen(state.points[0]);
        if (Math.hypot(px[0] - first[0], px[1] - first[1]) <= CLOSE_RADIUS_PX) {
          onChange({ ...state, closed: true }, true);
          return;
        }
      }
      onChange(
        {
          ...state,
          points: [...state.points, model],
          edgeTypes: [...state.edgeTypes, 'eave'],
          closed: false,
        },
        true,
      );
      return;
    }

    if (!state.closed) return;

    if (tool === 'edges') {
      const idx = hitEdge(px);
      if (idx === null) return;
      const next = [...state.edgeTypes];
      next[idx] = next[idx] === 'gable' ? 'eave' : 'gable';
      onChange({ ...state, edgeTypes: next }, true);
      return;
    }

    if (tool === 'pitch') {
      // An edge takes precedence over the face behind it: it is the smaller,
      // more deliberate target.
      const edge = hitEdge(px);
      if (edge !== null) {
        setSelection({ kind: 'edge', index: edge });
        return;
      }
      const face = hitFace(px);
      setSelection(face === null ? null : { kind: 'face', edgeIndex: face });
    }
  };

  const handleMove = (e: React.MouseEvent) => {
    const px = eventPoint(e);

    if (panFrom.current) {
      const p = panFrom.current;
      setView((v) => ({ ...v, tx: p.tx + (px[0] - p.px), ty: p.ty + (px[1] - p.py) }));
      return;
    }

    const model = snapped(toModel(px));
    setHover(model);
    onCursor(model);

    if (drag !== null && tool === 'points') {
      const pts = [...state.points];
      pts[drag] = model;
      // The first movement opens the undo step; the rest overwrite it, so the
      // whole drag comes back in one Ctrl+Z.
      onChange({ ...state, points: pts }, !dragOpened.current);
      dragOpened.current = true;
    }
  };

  const handleDown = (e: React.MouseEvent) => {
    const px = eventPoint(e);

    // Right button pans, everywhere and in every tool.
    if (e.button === 2) {
      panFrom.current = { px: px[0], py: px[1], tx: view.tx, ty: view.ty };
      return;
    }

    if (tool !== 'points' || !state.closed) return;
    for (let i = 0; i < state.points.length; i++) {
      const s = toScreen(state.points[i]);
      if (Math.hypot(px[0] - s[0], px[1] - s[1]) <= 10) {
        setDrag(i);
        dragOpened.current = false;
        return;
      }
    }
  };

  const endDrag = () => {
    setDrag(null);
    dragOpened.current = false;
    panFrom.current = null;
  };

  const handleWheel = (e: React.WheelEvent) => {
    const px = eventPoint(e);
    const before = toModel(px);
    const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
    const scale = Math.min(MAX_SCALE, Math.max(MIN_SCALE, view.scale * factor));
    // Keep the point under the cursor still — zooming to the pointer, not to
    // the corner, is the difference between usable and infuriating.
    setView({
      scale,
      tx: px[0] - before[0] * scale,
      ty: px[1] + before[1] * scale,
    });
  };

  const zoomBy = (factor: number) => {
    const centre: Point = [VIEW_W / 2, VIEW_H / 2];
    const before = toModel(centre);
    const scale = Math.min(MAX_SCALE, Math.max(MIN_SCALE, view.scale * factor));
    setView({
      scale,
      tx: centre[0] - before[0] * scale,
      ty: centre[1] + before[1] * scale,
    });
  };

  /** Frames the whole outline with a margin, or returns to the start view. */
  const fitToOutline = () => {
    if (state.points.length < 2) {
      setView(START_VIEW);
      return;
    }
    const xs = state.points.map((p) => p[0]);
    const ys = state.points.map((p) => p[1]);
    const w = Math.max(...xs) - Math.min(...xs);
    const h = Math.max(...ys) - Math.min(...ys);
    const scale = Math.min(
      MAX_SCALE,
      Math.max(MIN_SCALE, Math.min((VIEW_W * 0.8) / (w || 1), (VIEW_H * 0.8) / (h || 1))),
    );
    const cx = (Math.min(...xs) + Math.max(...xs)) / 2;
    const cy = (Math.min(...ys) + Math.max(...ys)) / 2;
    setView({ scale, tx: VIEW_W / 2 - cx * scale, ty: VIEW_H / 2 + cy * scale });
  };

  // The canvas owns the zoom, so the canvas listens for its key. The binding
  // itself still comes from the one table in `shortcuts.tsx`.
  useShortcuts(
    useCallback(
      (action) => {
        if (action === 'zoomFit') fitToOutline();
      },
      // fitToOutline closes over the current points; a stale one would frame
      // the previous outline.
      // eslint-disable-next-line react-hooks/exhaustive-deps
      [state.points],
    ),
  );

  /* -------------------------------------------------------------- drawing */

  const gridLines = useMemo(() => {
    const out: { x1: number; y1: number; x2: number; y2: number; w: number; c: string }[] =
      [];
    // Coarser grid when zoomed out, or the screen turns into a grey wash.
    const step = view.scale < 14 ? 5 : view.scale < 28 ? 1 : GRID_MINOR;

    const [x0] = toModel([0, 0]);
    const [x1] = toModel([VIEW_W, 0]);
    const [, y0] = toModel([0, VIEW_H]);
    const [, y1] = toModel([0, 0]);

    const from = Math.floor(Math.min(x0, y0) / step) * step;
    const to = Math.ceil(Math.max(x1, y1) / step) * step;
    // A hard cap: a deep zoom-out must not try to draw ten thousand lines.
    if ((to - from) / step > 400) return out;

    for (let m = from; m <= to; m += step) {
      const strong = Math.abs(m % 5) < 1e-9;
      const medium = !strong && Math.abs(m % 1) < 1e-9;
      const c = strong ? 'var(--grid5)' : medium ? 'var(--grid1)' : 'var(--grid05)';
      const w = strong ? 1.4 : 1;
      const [sx] = toScreen([m, 0]);
      const [, sy] = toScreen([0, m]);
      if (sx >= 0 && sx <= VIEW_W) out.push({ x1: sx, y1: 0, x2: sx, y2: VIEW_H, w, c });
      if (sy >= 0 && sy <= VIEW_H) out.push({ x1: 0, y1: sy, x2: VIEW_W, y2: sy, w, c });
    }
    return out;
  }, [toScreen, toModel, view.scale]);

  const screenPts = state.points.map(toScreen);
  const n = state.points.length;

  /** The edge being drawn right now, from the last point to the cursor. */
  const rubberBand =
    tool === 'draw' && !state.closed && n > 0 && hover
      ? {
          from: toScreen(state.points[n - 1]),
          to: toScreen(hover),
          lengthM: Math.hypot(
            hover[0] - state.points[n - 1][0],
            hover[1] - state.points[n - 1][1],
          ),
        }
      : null;

  const edgeLabels =
    state.closed && n >= 3
      ? state.points.map((p, i) => {
          const q = state.points[(i + 1) % n];
          const mid = toScreen([(p[0] + q[0]) / 2, (p[1] + q[1]) / 2]);
          return {
            i,
            x: mid[0],
            y: mid[1],
            length: Math.hypot(q[0] - p[0], q[1] - p[1]),
          };
        })
      : [];

  const closeSelection = () => {
    setSelection(null);
    setLengthDraft('');
  };

  const setPitchFor = (edgeIndex: number, value: number | null) => {
    const pitches = state.edgePitches
      ? [...state.edgePitches]
      : state.points.map(() => null);
    pitches[edgeIndex] = value;
    onChange({ ...state, edgePitches: pitches }, true);
  };

  const currentPitch = (edgeIndex: number): number =>
    state.edgePitches?.[edgeIndex] ?? pitchDeg;

  return (
    <div style={{ position: 'absolute', inset: 0 }}>
      <svg
        ref={svgRef}
        width="100%"
        height="100%"
        viewBox={`0 0 ${VIEW_W} ${VIEW_H}`}
        preserveAspectRatio="xMidYMid meet"
        style={{
          display: 'block',
          cursor: panFrom.current
            ? 'grabbing'
            : tool === 'draw' && !state.closed
              ? 'crosshair'
              : tool === 'pitch'
                ? 'pointer'
                : 'default',
        }}
        onClick={handleClick}
        onMouseMove={handleMove}
        onMouseDown={handleDown}
        onMouseUp={endDrag}
        onWheel={handleWheel}
        // The right button pans, so its menu would only ever get in the way.
        onContextMenu={(e) => e.preventDefault()}
        onMouseLeave={() => {
          setHover(null);
          onCursor(null);
          endDrag();
        }}
        role="application"
        aria-label={t.editor.drawTitle}
      >
        <rect width={VIEW_W} height={VIEW_H} fill="var(--canvas)" />
        {gridLines.map((l, i) => (
          <line key={i} x1={l.x1} y1={l.y1} x2={l.x2} y2={l.y2} stroke={l.c} strokeWidth={l.w} />
        ))}

        {/* The other buildings, dimmed — context to place against, not to edit */}
        {others.map((b, i) =>
          b.points.length < 3 ? null : (
            <polygon
              key={`o${i}`}
              points={b.points.map((p) => toScreen(p as Point).join(',')).join(' ')}
              fill="var(--ink3)"
              fillOpacity={0.1}
              stroke="var(--ink3)"
              strokeWidth={1.5}
              strokeDasharray="5 4"
              opacity={0.6}
            />
          ),
        )}

        {/* Roof faces — a faint fill so the articulation shows */}
        {measures?.faces.map((f, i) => {
          const chosen =
            selection?.kind === 'face' && selection.edgeIndex === f.edgeIndex;
          return (
            <polygon
              key={`f${i}`}
              points={f.outline.map((p) => toScreen(p as Point).join(',')).join(' ')}
              fill={chosen ? 'var(--accentSoft)' : 'var(--accentSoft)'}
              fillOpacity={chosen ? 1 : 0.45}
              stroke={chosen ? 'var(--accent)' : 'none'}
              strokeWidth={2}
            />
          );
        })}

        {/* The outline being drawn */}
        {n > 0 && (
          <polyline
            points={screenPts.map((p) => p.join(',')).join(' ')}
            fill="none"
            stroke={COLOR.eave}
            strokeWidth={2.5}
            strokeLinejoin="round"
          />
        )}
        {state.closed && n >= 3 && (
          <line
            x1={screenPts[n - 1][0]}
            y1={screenPts[n - 1][1]}
            x2={screenPts[0][0]}
            y2={screenPts[0][1]}
            stroke={COLOR.eave}
            strokeWidth={2.5}
          />
        )}

        {/* Edge types, drawn over the outline */}
        {state.closed &&
          state.edgeTypes.map((t, i) => {
            const a = screenPts[i];
            const b = screenPts[(i + 1) % n];
            if (!a || !b) return null;
            const chosen = selection?.kind === 'edge' && selection.index === i;
            return (
              <line
                key={`e${i}`}
                x1={a[0]}
                y1={a[1]}
                x2={b[0]}
                y2={b[1]}
                stroke={t === 'gable' ? COLOR.gable : COLOR.eave}
                strokeWidth={chosen ? 5 : 3}
                strokeLinecap="round"
              />
            );
          })}

        {/* Dormers, drawn on the face they stand on */}
        {measures?.dormers?.items.map((d, i) => (
          <polygon
            key={`d${i}`}
            points={d.footprint.map((p) => toScreen(p as Point).join(',')).join(' ')}
            fill="var(--accent)"
            fillOpacity={0.28}
            stroke="var(--accent)"
            strokeWidth={2}
          />
        ))}

        {/* The roof skeleton */}
        {measures?.segments.map((s, i) => {
          const a = toScreen([s.a[0], s.a[1]]);
          const b = toScreen([s.b[0], s.b[1]]);
          return (
            <line
              key={`s${i}`}
              x1={a[0]}
              y1={a[1]}
              x2={b[0]}
              y2={b[1]}
              stroke={COLOR[s.kind]}
              strokeWidth={2}
              strokeLinecap="round"
            />
          );
        })}

        {/* The edge being drawn, with its length as it grows */}
        {rubberBand && (
          <>
            <line
              x1={rubberBand.from[0]}
              y1={rubberBand.from[1]}
              x2={rubberBand.to[0]}
              y2={rubberBand.to[1]}
              stroke={COLOR.eave}
              strokeWidth={2}
              strokeDasharray="6 5"
              opacity={0.8}
            />
            <text
              x={(rubberBand.from[0] + rubberBand.to[0]) / 2}
              y={(rubberBand.from[1] + rubberBand.to[1]) / 2 - 8}
              textAnchor="middle"
              fontSize={13}
              fontWeight={600}
              fill="var(--ink)"
              stroke="var(--canvas)"
              strokeWidth={4}
              paintOrder="stroke"
            >
              {metres(rubberBand.lengthM)} {t.units.metres}
            </text>
          </>
        )}

        {/* Edge lengths — click one to type an exact value */}
        {edgeLabels.map((l) => (
          <g
            key={`l${l.i}`}
            style={{ cursor: 'text' }}
            onClick={(e) => {
              e.stopPropagation();
              setSelection({ kind: 'length', index: l.i });
              setLengthDraft(metres(l.length));
            }}
          >
            <text
              x={l.x}
              y={l.y - 7}
              textAnchor="middle"
              fontSize={13}
              fill="var(--ink2)"
              stroke="var(--canvas)"
              strokeWidth={4}
              paintOrder="stroke"
            >
              {metres(l.length)} {t.units.metres}
            </text>
          </g>
        ))}

        {/* Points */}
        {screenPts.map((p, i) => (
          <circle
            key={`p${i}`}
            cx={p[0]}
            cy={p[1]}
            r={tool === 'points' ? 6 : 4.5}
            fill="var(--canvas)"
            stroke={COLOR.eave}
            strokeWidth={2}
          />
        ))}

        {/* Snapping */}
        {hover && snap && !state.closed && (
          <circle cx={toScreen(hover)[0]} cy={toScreen(hover)[1]} r={3} fill={COLOR.eave} />
        )}
      </svg>

      {/* Zoom controls, out of the way in the corner */}
      <div
        style={{
          position: 'absolute',
          right: 14,
          bottom: 14,
          display: 'flex',
          flexDirection: 'column',
          gap: 6,
        }}
      >
        <ZoomButton label={t.editor.zoomIn} onClick={() => zoomBy(1.25)}>
          <PlusIcon />
        </ZoomButton>
        <ZoomButton label={t.editor.zoomOut} onClick={() => zoomBy(1 / 1.25)}>
          <MinusIcon />
        </ZoomButton>
        <ZoomButton label={t.editor.zoomFit} onClick={fitToOutline}>
          <FitIcon />
        </ZoomButton>
      </div>

      {selection?.kind === 'length' && (
        <EditPanel title={fill(t.editor.edgeLengthTitle, { n: selection.index + 1 })} onClose={closeSelection}>
          <form
            style={{ display: 'flex', gap: 8 }}
            onSubmit={(e) => {
              e.preventDefault();
              const v = Number.parseFloat(lengthDraft.replace(',', '.'));
              if (Number.isFinite(v) && v > 0) {
                onChange(
                  { ...state, ...setEdgeLength(state, selection.index, v) },
                  true,
                );
              }
              closeSelection();
            }}
          >
            <input
              className="input input-numeric"
              autoFocus
              value={lengthDraft}
              aria-label={t.gallery.length}
              onChange={(e) => setLengthDraft(e.target.value)}
              onFocus={(e) => e.currentTarget.select()}
              style={{ width: 110 }}
            />
            <button type="submit" className="btn btn-primary">
              {t.common.apply}
            </button>
          </form>
          <p style={{ margin: '10px 0 0', fontSize: 13, color: 'var(--ink3)' }}>
            {t.editor.edgeLengthHint}
          </p>
        </EditPanel>
      )}

      {selection?.kind === 'edge' && (
        <EditPanel title={fill(t.editor.edgeTitle, { n: selection.index + 1 })} onClose={closeSelection}>
          <PitchRow
            value={currentPitch(selection.index)}
            overridden={state.edgePitches?.[selection.index] != null}
            onChange={(v) => setPitchFor(selection.index, v)}
            onClear={() => setPitchFor(selection.index, null)}
          />
        </EditPanel>
      )}

      {selection?.kind === 'face' && (
        <EditPanel
          title={fill(t.editor.faceTitle, { n: selection.edgeIndex + 1 })}
          onClose={closeSelection}
        >
          <PitchRow
            value={currentPitch(selection.edgeIndex)}
            overridden={state.edgePitches?.[selection.edgeIndex] != null}
            onChange={(v) => setPitchFor(selection.edgeIndex, v)}
            onClear={() => setPitchFor(selection.edgeIndex, null)}
          />
          <hr style={{ border: 0, borderTop: '1px solid var(--line)', margin: '14px 0' }} />
          <DormerRow
            faceIndex={selection.edgeIndex}
            dormers={state.dormers ?? []}
            defaultPitch={pitchDeg}
            onChange={(next) => onChange({ ...state, dormers: next }, true)}
          />
        </EditPanel>
      )}
    </div>
  );
}

/* --------------------------------------------------------------- helpers */


function ZoomButton({
  children,
  label,
  onClick,
}: {
  children: React.ReactNode;
  label: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      title={label}
      style={{
        width: 36,
        height: 36,
        borderRadius: 8,
        border: '1px solid var(--line)',
        background: 'var(--surface)',
        color: 'var(--ink2)',
        fontSize: 17,
        lineHeight: 1,
        cursor: 'pointer',
      }}
    >
      {children}
    </button>
  );
}

function EditPanel({
  title,
  children,
  onClose,
}: {
  title: string;
  children: React.ReactNode;
  onClose: () => void;
}) {
  const { t } = useI18n();
  return (
    <div
      className="popover"
      role="dialog"
      aria-label={title}
      style={{ position: 'absolute', left: 16, top: 16, padding: 14, minWidth: 250 }}
    >
      <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 12 }}>
        <strong style={{ fontSize: 15, color: 'var(--ink)' }}>{title}</strong>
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
            fontSize: 16,
          }}
        >
          <CloseIcon />
        </button>
      </div>
      {children}
    </div>
  );
}

function PitchRow({
  value,
  overridden,
  onChange,
  onClear,
}: {
  value: number;
  overridden: boolean;
  onChange: (v: number) => void;
  onClear: () => void;
}) {
  const { t } = useI18n();
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
      <label style={{ fontSize: 14, color: 'var(--ink2)' }}>
        {t.editor.pitch}
        <div style={{ display: 'flex', gap: 6, marginTop: 6 }}>
          <button
            type="button"
            className="btn"
            aria-label={t.editor.pitchDegrees}
            onClick={() => onChange(Math.max(1, value - 1))}
          >
            −
          </button>
          <input
            className="input input-numeric"
            value={value}
            aria-label={t.editor.pitchDegrees}
            onChange={(e) => {
              const v = Number.parseInt(e.target.value, 10);
              if (Number.isFinite(v) && v >= 1 && v <= 89) onChange(v);
            }}
            style={{ width: 70, textAlign: 'center' }}
          />
          <button
            type="button"
            className="btn"
            aria-label={t.editor.pitchDegrees}
            onClick={() => onChange(Math.min(89, value + 1))}
          >
            +
          </button>
        </div>
      </label>
      {overridden ? (
        <button type="button" className="btn btn-ghost" onClick={onClear}>
          {t.editor.pitchReset}
        </button>
      ) : (
        <p style={{ margin: 0, fontSize: 13, color: 'var(--ink3)' }}>
          {t.editor.pitchFollowsRoof}
        </p>
      )}
    </div>
  );
}

/** Adding and removing dormers on one roof face. */
function DormerRow({
  faceIndex,
  dormers,
  defaultPitch,
  onChange,
}: {
  faceIndex: number;
  dormers: Dormer[];
  defaultPitch: number;
  onChange: (next: Dormer[]) => void;
}) {
  const { t } = useI18n();
  const mine = dormers.filter((d) => d.faceIndex === faceIndex);

  const add = (kind: DormerKind) => {
    // Placed a little along the eave so it lands on the face rather than in a
    // corner, where a hip roof has no room for it.
    const alongM = 2 + mine.length * 3.5;
    onChange([
      ...dormers,
      {
        kind,
        faceIndex,
        alongM,
        widthM: 2,
        depthM: 1.5,
        pitchDeg: Math.max(1, Math.min(89, defaultPitch)),
        frontHeightM: 1.2,
      },
    ]);
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
      <strong style={{ fontSize: 14, color: 'var(--ink)' }}>{t.dormers.title}</strong>

      {mine.length > 0 ? (
        <ul style={{ margin: 0, padding: 0, listStyle: 'none', display: 'grid', gap: 6 }}>
          {mine.map((d, i) => (
            <li
              key={i}
              style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 14 }}
            >
              <span style={{ flex: 1, color: 'var(--ink2)' }}>
                {t.dormers[d.kind]} {d.widthM} × {d.depthM} m
              </span>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => onChange(dormers.filter((x) => x !== d))}
              >
                <TrashIcon size={14} />
                {t.common.remove}
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p style={{ margin: 0, fontSize: 13, color: 'var(--ink3)' }}>
          {t.dormers.none}
        </p>
      )}

      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
        {DORMER_KINDS.map((k) => (
          <button
            key={k}
            type="button"
            className="btn"
            style={{ fontSize: 13 }}
            onClick={() => add(k)}
          >
            <PlusIcon size={13} />
            {t.dormers[k]}
          </button>
        ))}
      </div>
    </div>
  );
}

function distToSegment(p: Point, a: Point, b: Point): number {
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const len2 = dx * dx + dy * dy;
  if (len2 === 0) return Math.hypot(p[0] - a[0], p[1] - a[1]);
  let t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2;
  t = Math.max(0, Math.min(1, t));
  return Math.hypot(p[0] - (a[0] + t * dx), p[1] - (a[1] + t * dy));
}

function pointInPolygon(p: Point, poly: Point[]): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i];
    const [xj, yj] = poly[j];
    if (yi > p[1] !== yj > p[1] && p[0] < ((xj - xi) * (p[1] - yi)) / (yj - yi) + xi) {
      inside = !inside;
    }
  }
  return inside;
}
