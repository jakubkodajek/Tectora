'use client';

/* The project in three dimensions.
 *
 * What replaced the old software renderer is not really the drawing — a few
 * hundred triangles were never the problem — but what a real renderer makes
 * possible: a sun that stands where the sun stands over that town, a shadow
 * the roof genuinely casts, and orthographic views a roofer can read a
 * dimension off. All of that is a matter of *where the light is*, and doing
 * that by hand in SVG would have meant writing a shadow volume.
 *
 * The geometry itself is not decided here. `lib/roof-model.ts` turns the
 * buildings into triangles and can be tested; this file puts them on screen.
 */

import { Canvas, useThree } from '@react-three/fiber';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import * as THREE from 'three';
import { useI18n } from '@/lib/i18n';
import { useTheme } from '@/components/theme-provider';
import { buildScene, type ModelInput, type SceneModel } from '@/lib/roof-model';
import { sunDirection } from '@/lib/sun';

export type View3D = 'free' | 'top' | 'front' | 'side';

/** The colours come from the stylesheet, so the model follows the theme. */
type Palette = {
  roof: string;
  wall: string;
  ground: string;
  ridge: string;
  hip: string;
  valley: string;
  rake: string;
};

const TOKENS: Record<keyof Palette, string> = {
  roof: '--accent',
  wall: '--surface3',
  ground: '--surface2',
  ridge: '--ridge',
  hip: '--hip',
  valley: '--valley',
  rake: '--gable',
};

const FALLBACK: Palette = {
  roof: '#4b82f5',
  wall: '#8b95a1',
  ground: '#1b222a',
  ridge: '#e11d48',
  hip: '#9333ea',
  valley: '#0d9488',
  rake: '#ea580c',
};

function readPalette(): Palette {
  if (typeof window === 'undefined') return FALLBACK;
  const style = getComputedStyle(document.documentElement);
  const out = { ...FALLBACK };
  for (const [key, token] of Object.entries(TOKENS)) {
    const value = style.getPropertyValue(token).trim();
    if (value) out[key as keyof Palette] = value;
  }
  return out;
}

/* ------------------------------------------------------------------ scene */

function Surfaces({ scene, palette }: { scene: SceneModel; palette: Palette }) {
  const roof = useMemo(() => geometryFrom(scene.roof), [scene.roof]);
  const walls = useMemo(() => geometryFrom(scene.walls), [scene.walls]);

  /*
   * A BufferGeometry holds buffers on the GPU, and dropping the last
   * reference to it does not free them — WebGL has no finalizer. The editor
   * rebuilds these on every edit, so an afternoon of drawing leaked a
   * geometry per keystroke until the context was lost. `useEffect` returning
   * a disposer runs on the OLD value before the new one takes over, which is
   * exactly when the old buffers stop being needed.
   */
  useEffect(() => () => roof.dispose(), [roof]);
  useEffect(() => () => walls.dispose(), [walls]);

  return (
    <>
      <mesh geometry={roof} castShadow receiveShadow>
        {/* Two-sided: a roof seen from below is still a roof, and the eye
            notices a hole in it long before it notices a normal. */}
        <meshStandardMaterial
          color={palette.roof}
          side={THREE.DoubleSide}
          roughness={0.85}
          metalness={0}
        />
      </mesh>

      {walls.attributes.position ? (
        <mesh geometry={walls} castShadow receiveShadow>
          <meshStandardMaterial
            color={palette.wall}
            side={THREE.DoubleSide}
            roughness={0.95}
            metalness={0}
          />
        </mesh>
      ) : null}
    </>
  );
}

function geometryFrom(positions: number[]): THREE.BufferGeometry {
  const g = new THREE.BufferGeometry();
  if (positions.length > 0) {
    g.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
    g.computeVertexNormals();
  }
  return g;
}

/** Ridges, hips, valleys and rakes, in the legend the 2D view uses. */
function Edges({ scene, palette }: { scene: SceneModel; palette: Palette }) {
  const groups = useMemo(() => {
    const byKind: Record<string, number[]> = {};
    for (const e of scene.edges) {
      (byKind[e.kind] ??= []).push(e.a[0], e.a[1], e.a[2], e.b[0], e.b[1], e.b[2]);
    }
    return Object.entries(byKind).map(([kind, positions]) => ({
      kind: kind as keyof Palette,
      geometry: geometryFrom(positions),
    }));
  }, [scene.edges]);

  // Same as the surfaces: the GPU buffers behind these have to be handed
  // back, and the old set is exactly what the cleanup closes over.
  useEffect(
    () => () => {
      for (const g of groups) g.geometry.dispose();
    },
    [groups],
  );

  return (
    <>
      {groups.map(({ kind, geometry }) => (
        <lineSegments key={kind} geometry={geometry}>
          <lineBasicMaterial color={palette[kind]} />
        </lineSegments>
      ))}
    </>
  );
}

/**
 * The ground, which exists only to catch the shadow.
 *
 * A visible plane would fight with the page background at every angle; a
 * shadow material draws nothing but the darkness falling on it.
 */
function Ground({ scene }: { scene: SceneModel }) {
  const size = scene.spanM * 6;
  return (
    <mesh
      receiveShadow
      position={[scene.centre[0], scene.centre[1], scene.minZ - 0.01]}
      rotation={[0, 0, 0]}
    >
      <planeGeometry args={[size, size]} />
      <shadowMaterial opacity={0.28} />
    </mesh>
  );
}

/* ----------------------------------------------------------------- camera */

type Orbit = { yaw: number; tilt: number; zoom: number };

const START: Orbit = { yaw: -0.9, tilt: 0.9, zoom: 1 };

/**
 * Places the camera and draws.
 *
 * Nothing in this scene moves on its own, so there is no animation loop: the
 * canvas is drawn when something changes and then left alone. That is why the
 * component sits last among the Canvas children — effects run child first, so
 * by the time this one draws, every mesh and material above it has already
 * been committed.
 *
 * The free view is perspective, because that is what a building looks like.
 * The three fixed views are orthographic, because that is what a drawing
 * looks like — parallel edges stay parallel and a length on screen is a
 * length on the roof.
 */
function Rig({
  scene,
  view,
  orbit,
  revision,
}: {
  scene: SceneModel;
  view: View3D;
  orbit: Orbit;
  /** Bumped by anything that changes the picture but not the camera. */
  revision: number;
}) {
  const { size, set, advance } = useThree();

  const perspective = useMemo(() => new THREE.PerspectiveCamera(38, 1, 0.1, 5000), []);
  const orthographic = useMemo(
    () => new THREE.OrthographicCamera(-1, 1, 1, -1, -5000, 5000),
    [],
  );
  const camera = view === 'free' ? perspective : orthographic;

  useEffect(() => {
    // R3F fits the camera to the viewport unless told the code owns it, and
    // for an orthographic camera that means a frustum measured in pixels.
    // `manual` is R3F's flag, not one of Three's, hence the cast.
    (perspective as unknown as { manual: boolean }).manual = true;
    (orthographic as unknown as { manual: boolean }).manual = true;
  }, [perspective, orthographic]);

  useEffect(() => {
    set({ camera });
  }, [camera, set]);

  useEffect(() => {
    const target = new THREE.Vector3(
      scene.centre[0],
      scene.centre[1],
      (scene.minZ + scene.maxZ) / 2,
    );
    const aspect = size.width / Math.max(size.height, 1);
    const far = scene.spanM * 4 + 50;

    if (view === 'free') {
      const radius = (scene.spanM * 1.9) / orbit.zoom;
      perspective.aspect = aspect;
      perspective.position.set(
        target.x + radius * Math.cos(orbit.tilt) * Math.cos(orbit.yaw),
        target.y + radius * Math.cos(orbit.tilt) * Math.sin(orbit.yaw),
        target.z + radius * Math.sin(orbit.tilt),
      );
      perspective.up.set(0, 0, 1);
      perspective.lookAt(target);
      perspective.updateProjectionMatrix();
    } else {
      // Room for the tallest ridge as well as the widest wing, plus a margin
      // so the model never touches the edge of the frame.
      const half = (Math.max(scene.spanM, scene.maxZ - scene.minZ) * 0.62) / orbit.zoom;
      orthographic.left = -half * aspect;
      orthographic.right = half * aspect;
      orthographic.top = half;
      orthographic.bottom = -half;

      if (view === 'top') {
        orthographic.position.set(target.x, target.y, target.z + far);
        orthographic.up.set(0, 1, 0);
      } else if (view === 'front') {
        orthographic.position.set(target.x, target.y - far, target.z);
        orthographic.up.set(0, 0, 1);
      } else {
        orthographic.position.set(target.x + far, target.y, target.z);
        orthographic.up.set(0, 0, 1);
      }
      orthographic.lookAt(target);
      orthographic.updateProjectionMatrix();
    }

    advance(performance.now());
  }, [scene, view, orbit, size, revision, camera, perspective, orthographic, advance]);

  return null;
}

/** The sun, with a shadow camera wrapped tightly around the project. */
function Sun({
  scene,
  direction,
}: {
  scene: SceneModel;
  direction: readonly [number, number, number];
}) {
  const light = useRef<THREE.DirectionalLight>(null);
  const distance = scene.spanM * 3 + 20;
  const half = scene.spanM * 1.6 + 6;

  useEffect(() => {
    const l = light.current;
    if (!l) return;
    l.target.position.set(scene.centre[0], scene.centre[1], scene.minZ);
    l.target.updateMatrixWorld();
    // A shadow camera any wider than the project spends its resolution on
    // empty ground, and the shadow edges go soft and wrong.
    l.shadow.camera.left = -half;
    l.shadow.camera.right = half;
    l.shadow.camera.top = half;
    l.shadow.camera.bottom = -half;
    l.shadow.camera.near = 0.5;
    l.shadow.camera.far = distance * 2.5;
    l.shadow.camera.updateProjectionMatrix();
  }, [scene, half, distance]);

  return (
    <directionalLight
      ref={light}
      castShadow
      intensity={2.1}
      position={[
        scene.centre[0] + direction[0] * distance,
        scene.centre[1] + direction[1] * distance,
        scene.minZ + direction[2] * distance,
      ]}
      shadow-mapSize-width={2048}
      shadow-mapSize-height={2048}
      shadow-bias={-0.0006}
    />
  );
}

/** Hands the WebGL context back out, so the view can be saved as a picture. */
function Capture({ onReady }: { onReady: (gl: THREE.WebGLRenderer) => void }) {
  const { gl } = useThree();
  useEffect(() => onReady(gl), [gl, onReady]);
  return null;
}

/* ------------------------------------------------------------------- view */

export function Roof3D({
  buildings,
  projectName,
  lat,
  lon,
}: {
  buildings: readonly ModelInput[];
  projectName: string;
  lat: number | null;
  lon: number | null;
}) {
  const { t } = useI18n();
  const { mode } = useTheme();
  const [orbit, setOrbit] = useState<Orbit>(START);
  const [view, setView] = useState<View3D>('free');
  const [palette, setPalette] = useState<Palette>(FALLBACK);
  const drag = useRef<{ x: number; y: number } | null>(null);
  const renderer = useRef<THREE.WebGLRenderer | null>(null);

  // The stylesheet is the source of the colours, and it changes with the
  // theme — including when the system flips it under a running tab.
  useEffect(() => {
    setPalette(readPalette());
  }, [mode]);

  const scene = useMemo(() => buildScene(buildings), [buildings]);

  // Colours and the sun change the picture without moving the camera, and in
  // demand mode nothing would redraw on their own.
  const revision = useMemo(() => Date.now(), [palette, buildings, lat, lon]);

  // Recomputed on every render, deliberately: an afternoon shadow at four is
  // not the shadow at nine, and the view is opened fresh each time.
  const direction = useMemo(() => sunDirection(lat, lon, new Date()), [lat, lon]);

  const savePng = useCallback(() => {
    const gl = renderer.current;
    if (!gl) return;
    const link = document.createElement('a');
    link.download = `${projectName.trim() || 'tectora'}-3d.png`;
    link.href = gl.domElement.toDataURL('image/png');
    link.click();
  }, [projectName]);

  if (!scene) {
    return (
      <div
        style={{
          position: 'absolute', inset: 0, display: 'flex',
          alignItems: 'center', justifyContent: 'center',
          color: 'var(--ink3)', fontSize: 16,
        }}
      >
        {t.editor.drawFirst}
      </div>
    );
  }

  return (
    <div style={{ position: 'absolute', inset: 0, background: 'var(--surface2)' }}>
      <Canvas
        shadows
        // Nothing here animates. A roof that is not being dragged does not
        // need sixty frames a second of the same picture.
        frameloop="demand"
        // Without this the canvas is blank the moment it is read back, and
        // the PNG would be an empty picture.
        gl={{ preserveDrawingBuffer: true, antialias: true }}
        style={{ touchAction: 'none', cursor: view === 'free' ? 'grab' : 'default' }}
        role="application"
        aria-label={t.editor.view3dHint}
        onPointerDown={(e) => {
          if (view !== 'free') return;
          drag.current = { x: e.clientX, y: e.clientY };
        }}
        onPointerMove={(e) => {
          if (!drag.current) return;
          const dx = e.clientX - drag.current.x;
          const dy = e.clientY - drag.current.y;
          drag.current = { x: e.clientX, y: e.clientY };
          setOrbit((o) => ({
            ...o,
            yaw: o.yaw - dx * 0.008,
            // Stop just short of straight overhead and of the horizon: at
            // either the view flips over and the roof reads inside out.
            tilt: Math.max(0.08, Math.min(1.5, o.tilt + dy * 0.006)),
          }));
        }}
        onPointerUp={() => {
          drag.current = null;
        }}
        onPointerLeave={() => {
          drag.current = null;
        }}
        onWheel={(e) =>
          setOrbit((o) => ({
            ...o,
            zoom: Math.max(0.3, Math.min(5, o.zoom * (e.deltaY < 0 ? 1.1 : 0.9))),
          }))
        }
      >
        <Capture onReady={(gl) => {
          renderer.current = gl;
        }} />
        <Sun scene={scene} direction={direction} />
        {/* Enough ambient light that a face turned away from the sun still
            shows its shape, and not so much that the shading disappears. */}
        <ambientLight intensity={0.55} />
        <hemisphereLight intensity={0.35} groundColor={palette.ground} />
        <Surfaces scene={scene} palette={palette} />
        <Edges scene={scene} palette={palette} />
        <Ground scene={scene} />
        <Rig scene={scene} view={view} orbit={orbit} revision={revision} />
      </Canvas>

      <div
        style={{
          position: 'absolute', left: 14, top: 14, display: 'flex', gap: 6,
          flexWrap: 'wrap', alignItems: 'center',
        }}
      >
        {(['free', 'top', 'front', 'side'] as const).map((v) => (
          <button
            key={v}
            type="button"
            className="btn btn-ghost"
            aria-pressed={view === v}
            onClick={() => setView(v)}
            style={{
              minHeight: 34,
              padding: '0 12px',
              fontSize: 14,
              background: view === v ? 'var(--surface3)' : 'var(--surface)',
            }}
          >
            {t.view3d[v]}
          </button>
        ))}

        <button
          type="button"
          className="btn btn-ghost"
          onClick={() => {
            setOrbit(START);
            setView('free');
          }}
          style={{ minHeight: 34, padding: '0 12px', fontSize: 14, background: 'var(--surface)' }}
        >
          {t.view3d.reset}
        </button>

        <button
          type="button"
          className="btn btn-ghost"
          onClick={savePng}
          style={{ minHeight: 34, padding: '0 12px', fontSize: 14, background: 'var(--surface)' }}
        >
          {t.view3d.png}
        </button>
      </div>
    </div>
  );
}
