<script lang="ts">
  import { ui } from "../state/theme.svelte";
  import { minOf } from "../plan/extent";
  import { releaseRenderer } from "./webgl";
  import Icon from "../components/Icon.svelte";
  import { onMount, untrack } from "svelte";
  import * as THREE from "three";
  import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
  import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
  import { LineSegments2 } from "three/examples/jsm/lines/LineSegments2.js";
  import { LineSegmentsGeometry } from "three/examples/jsm/lines/LineSegmentsGeometry.js";
  import type { CalcResult, LineRef, Point2, Project, Selection } from "../core/types";
  import { LINE_TOKENS } from "../editor/lineinfo";
  import { materialToken } from "../core/materials";
  import type { ItemRef, PlanTarget } from "../editor/items";
  import { t } from "../i18n/index.svelte";
  import { radiogroup } from "../components/tabs";
  import { hscroll } from "../components/hscroll";
  import { hostParts, isDormerFace, slopeAt } from "../editor/dormers";
  import { isConvex, windowOutline } from "../editor/openings";
  import { chimneyTop, clipConvex, coveredByDormer, crossingIndex, dormerFaces, dormerWallLines, manualFacePoly, planBox, onWallLine, outgrows, planArea, planeOf, wallTriangles, wallUnderRoof, gableShownByWall, inwardNormal, type Extent, type Poly3 } from "./scene3d";
  import { presets } from "../state/settings.svelte";

  let {
    project,
    result,
    selection,
    item = null,
    onpick,
    oncontext,
    onitemdbl,
    lineMarks = [],
    onlinehover,
    onlinepick,
  }: {
    project: Project;
    result: CalcResult | null;
    selection: Selection;
    /** The selected dormer, chimney, window, opening or hand-drawn shape. */
    item?: ItemRef | null;
    /** Left click on an object or a roof face (selects it). */
    onpick?: (target: PlanTarget) => void;
    /** Right click without dragging. */
    oncontext?: (target: PlanTarget, client: { x: number; y: number }, world: Point2) => void;
    /** A double-click on an object: open its properties. */
    onitemdbl?: (item: ItemRef) => void;
    /** Roof lines drawn highlighted (the one under the pointer, the pinned one). */
    lineMarks?: LineRef[];
    /** The pointer came onto a roof line (or left it: null). */
    onlinehover?: (line: LineRef | null) => void;
    /** A click on a roof line: pin its details. */
    onlinepick?: (line: LineRef) => void;
  } = $props();

  let host: HTMLDivElement;
  let renderer: THREE.WebGLRenderer;
  let scene: THREE.Scene;
  let camera: THREE.PerspectiveCamera;
  let controls: OrbitControls;
  let content = new THREE.Group();
  let framed = false;
  /** The extent the camera was last framed for; a scene growing past it reframes (UI-007). */
  let framedFor: Extent | null = null;
  const extentOf = (b: THREE.Box3): Extent => ({ min: [b.min.x, b.min.y, b.min.z], max: [b.max.x, b.max.y, b.max.z] });

  /** How far a roof window's frame stands above the roof and its frame width, m
   *  [no source: display only, typical roof-window proportions]. */
  const WINDOW_PROUD = 0.09;
  const WINDOW_FRAME = 0.07;
  /** Screen width of the roof lines, px. */
  const LINE_PX = 2.5;

  let groundMat: THREE.MeshStandardMaterial;
  const lineMats: LineMaterial[] = [];
  /** Every roof line of the scene, in world space, for the pointer to find. */
  let pickLines: { ref: LineRef; a: THREE.Vector3; b: THREE.Vector3 }[] = [];
  /** The highlighted lines, drawn over everything (no rebuild of the scene). */
  let marks = new THREE.Group();
  /** Pointer distance to a line that still counts as on it, px. */
  const PICK_PX = 7;

  /**
   * The token values read during one `build`: each `getComputedStyle` read
   * forced a style and layout pass, which with a long label in the Results
   * froze the window for seconds (r23 HUNT-2203). Null outside a build.
   */
  let tokenCache: Map<string, string> | null = null;
  /** A colour token from app.css (light or dark, as currently applied). */
  function token(name: string, fallback = "#808080"): THREE.Color {
    let v = tokenCache?.get(name);
    if (v === undefined) {
      v = host ? getComputedStyle(host).getPropertyValue(name).trim() : "";
      tokenCache?.set(name, v);
    }
    const c = new THREE.Color();
    try {
      c.setStyle(v || fallback);
    } catch {
      c.setStyle(fallback);
    }
    return c;
  }

  // Plan (x, y) with height z maps to three.js (x, z, -y): y-up world.
  const v3 = (p: [number, number, number]) => new THREE.Vector3(p[0], p[2], -p[1]);

  /** A mesh of plan-triangulated polygons lying in planes (`pts` in plan x, y, z). */
  function polyMesh(outer: Poly3, holes: Poly3[], mat: THREE.Material, target?: PlanTarget): THREE.Mesh {
    const contour = outer.map((p) => new THREE.Vector2(p[0], p[1]));
    const hs = holes.map((h) => h.map((p) => new THREE.Vector2(p[0], p[1])));
    const tris = THREE.ShapeUtils.triangulateShape(contour, hs);
    const g = new THREE.BufferGeometry().setFromPoints([...outer, ...holes.flat()].map(v3));
    g.setIndex(tris.flat());
    g.computeVertexNormals();
    const m = new THREE.Mesh(g, mat);
    if (target) m.userData.target = target;
    return m;
  }

  /** A vertical or sloped quad strip p0 p1 p2 p3 (plan x, y, z). */
  function quad(ps: Poly3, mat: THREE.Material, target?: PlanTarget): THREE.Mesh {
    const g = new THREE.BufferGeometry().setFromPoints(ps.map(v3));
    g.setIndex(ps.length === 4 ? [0, 1, 2, 0, 2, 3] : [0, 1, 2]);
    g.computeVertexNormals();
    const m = new THREE.Mesh(g, mat);
    if (target) m.userData.target = target;
    return m;
  }

  /** A mesh of the given triangles (indices into `ps`, plan x, y, z). */
  function indexedMesh(ps: Poly3, idx: number[], mat: THREE.Material, target?: PlanTarget): THREE.Mesh {
    const g = new THREE.BufferGeometry().setFromPoints(ps.map(v3));
    g.setIndex(idx);
    g.computeVertexNormals();
    const m = new THREE.Mesh(g, mat);
    if (target) m.userData.target = target;
    return m;
  }

  /**
   * The band between two rings of equal length (plan x, y, z), flat-shaded:
   * a tower tier between its rings, or a shaft between its foot and its top.
   */
  function bandMesh(a: Poly3, b: Poly3, mat: THREE.Material, target?: PlanTarget): THREE.Mesh | null {
    const n = Math.min(a.length, b.length);
    if (n < 2) return null;
    const pos: number[] = [];
    const put = (p: [number, number, number]) => pos.push(p[0], p[2], -p[1]);
    for (let k = 0; k < n; k++) {
      const j = (k + 1) % n;
      put(a[k]); put(a[j]); put(b[j]);
      put(a[k]); put(b[j]); put(b[k]);
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
    g.computeVertexNormals();
    const m = new THREE.Mesh(g, mat);
    if (target) m.userData.target = target;
    return m;
  }

  /** True when the vertical polygon `g` stands on the wall line a–b (within 2 cm). */
  function onWall(g: Poly3, a: Point2, b: Point2): boolean {
    const len = Math.hypot(b.x - a.x, b.y - a.y);
    if (len < 1e-6) return false;
    return g.every((p) => Math.abs((p[0] - a.x) * (b.y - a.y) - (p[1] - a.y) * (b.x - a.x)) / len < 0.02);
  }

  /** A prism over a plan polygon from z0 to z1. */
  function prism(corners: Point2[], z0: number, z1: number, mat: THREE.Material, target?: PlanTarget): THREE.Mesh {
    const shape = new THREE.Shape(corners.map((p) => new THREE.Vector2(p.x, p.y)));
    const g = new THREE.ExtrudeGeometry(shape, { depth: Math.max(0.01, z1 - z0), bevelEnabled: false });
    // Shape plane (x, y) extruded along +z; turn it into the y-up world.
    g.rotateX(-Math.PI / 2);
    g.translate(0, z0, 0);
    const m = new THREE.Mesh(g, mat);
    if (target) m.userData.target = target;
    return m;
  }

  // The scene is built from plain copies, once per job and result: every
  // read of the reactive props inside the loops below cost seconds on a job
  // of 200 buildings (UI-602). The roof-height and line-crossing lookups are
  // built once per result, bounded by plan boxes.
  const plainProject = $derived($state.snapshot(project) as Project);
  const plainResult = $derived($state.snapshot(result) as CalcResult | null);
  const heights = $derived(hostParts(plainResult));
  const crossingsOf = $derived(crossingIndex(plainResult?.parts));
  /** Materials of the scene built last, disposed with it (also the selected ones not in use). */
  let builtMats: THREE.Material[] = [];

  /** What a mesh shows as selected: the wall or roof face of `selection`, or the selected object. */
  const edgeKey = (part: number, edge: number) => `edge:${part}:${edge}`;
  const itemKey = (it: ItemRef) => `item:${it.kind}:${it.index}`;
  /** Marks `m` as showing `sel` instead of its own material while `key` is selected. */
  function selectable<M extends THREE.Mesh>(m: M, key: string, sel: THREE.Material): M {
    m.userData.selKey = key;
    m.userData.base = m.material;
    m.userData.sel = sel;
    return m;
  }

  /**
   * Shows the selection: only the materials of the meshes change. The
   * scene used to be rebuilt on every click (UI-602).
   */
  function highlight() {
    const keys = new Set<string>();
    if (selection) keys.add(edgeKey(selection.part, selection.edge));
    if (item) keys.add(itemKey(item));
    const shown = new Set<string>();
    content.traverse((o) => {
      const m = o as THREE.Mesh;
      const key = m.userData?.selKey as string | undefined;
      if (key === undefined) return;
      const want = keys.has(key) ? m.userData.sel : m.userData.base;
      if (m.material !== want) m.material = want;
      if (want === m.userData.sel) shown.add(key);
    });
    // What the view shows selected, for the tests (TEST-704).
    if (host) host.dataset.selected = [...shown].sort().join(" ");
  }

  function build() {
    if (!scene) return;
    tokenCache = new Map();
    try {
      buildScene();
    } finally {
      tokenCache = null;
    }
  }

  function buildScene() {
    if (!scene) return;
    const project = plainProject;
    const result = plainResult;
    const hostHeightAt = (_: unknown, p: Point2) => heights.top(p);
    scene.remove(content);
    content.traverse((o) => {
      const m = o as THREE.Mesh;
      m.geometry?.dispose();
      const mat = m.material as THREE.Material | THREE.Material[] | undefined;
      if (Array.isArray(mat)) mat.forEach((x) => x.dispose());
      else mat?.dispose();
    });
    for (const m of builtMats) m.dispose();
    content = new THREE.Group();
    lineMats.length = 0;
    pickLines = [];
    groundMat?.color.copy(token("--scene-ground"));

    // Colours come from the theme tokens (app.css, --scene-*), as in the plan:
    // a selected wall or roof face is --focus, a selected object --accent.
    const roofMat = new THREE.MeshStandardMaterial({
      color: token("--scene-roof"),
      roughness: 0.8,
      metalness: 0.0,
      side: THREE.DoubleSide,
      polygonOffset: true,
      polygonOffsetFactor: 1,
      polygonOffsetUnits: 1,
    });
    const selMat = roofMat.clone();
    selMat.color.copy(token("--focus"));
    // Sheet metal and the other materials in their own colours (tiles are
    // --scene-roof): one material per token, made when a face needs it.
    const matByToken = new Map<string, THREE.MeshStandardMaterial>([["--scene-roof", roofMat]]);
    const faceMat = (m: number | undefined) => {
      const tok = materialToken(m ?? 1);
      let mat = matByToken.get(tok);
      if (!mat) {
        mat = roofMat.clone();
        mat.color.copy(token(tok));
        if (tok === "--mat-sheet") {
          mat.roughness = 0.45;
          mat.metalness = 0.35;
        }
        matByToken.set(tok, mat);
      }
      return mat;
    };
    // Walls end exactly on the underside of the roof: pushed further back in
    // depth than the roof, so their top edges never show through it (UI-001).
    const wallMat = new THREE.MeshStandardMaterial({
      color: token("--scene-wall"),
      roughness: 0.9,
      side: THREE.DoubleSide,
      polygonOffset: true,
      polygonOffsetFactor: 3,
      polygonOffsetUnits: 6,
    });
    // A selected dormer is an object: --accent, like in the plan.
    const selDormerMat = roofMat.clone();
    selDormerMat.color.copy(token("--accent"));
    const selWallMat = wallMat.clone();
    selWallMat.color.lerp(token("--accent"), 0.45);
    const brickMat = new THREE.MeshStandardMaterial({ color: token("--scene-brick"), roughness: 0.85 });
    const capMat = new THREE.MeshStandardMaterial({ color: token("--scene-metal"), roughness: 0.6 });
    const frameMat = new THREE.MeshStandardMaterial({ color: token("--scene-metal"), roughness: 0.45, metalness: 0.2, side: THREE.DoubleSide });
    // Glass glows a little so a window reads as glass on every face, lit or not.
    const glass = token("--window");
    const glassMat = new THREE.MeshStandardMaterial({
      color: glass,
      emissive: glass.clone().multiplyScalar(0.35),
      roughness: 0.15,
      metalness: 0.1,
      side: THREE.DoubleSide,
    });
    const holeMat = new THREE.MeshStandardMaterial({ color: token("--scene-hole"), roughness: 1, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -2 });
    const selObjMat = new THREE.MeshStandardMaterial({ color: token("--accent"), roughness: 0.6, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -4 });

    // Walls: from the ground up to the underside of the roof over the wall
    // line (scene3d.wallUnderRoof), so the building is closed from every
    // side and at every height. The roof decides the top; the building
    // height is the top only where no roof is over the wall.
    const walls: { wall: Poly3; inward: Point2; overhang: number }[][] = project.parts.map(() => []);
    project.parts.forEach((part, pi) => {
      const n = part.edges.length;
      const corners = part.edges.map((e) => e.start);
      part.edges.forEach((e, i) => {
        const b = part.edges[(i + 1) % n];
        if (Math.hypot(b.start.x - e.start.x, b.start.y - e.start.y) < 1e-6) return;
        const target: PlanTarget = { type: "edge", part: pi, edge: i };
        const inward = inwardNormal(corners, e.start, b.start);
        const fallback = part.height ?? Math.min(e.eave_height, b.eave_height);
        // The building's own roof first; under a joined roof the other one.
        const roofAt = (p: Point2) => heights.of(pi, p) ?? heights.top(p);
        const wall = wallUnderRoof(e.start, b.start, inward, crossingsOf(e.start, b.start), roofAt, fallback);
        const idx = wallTriangles(wall);
        if (!idx) return;
        walls[pi].push({ wall, inward, overhang: e.overhang ?? 0 });
        content.add(indexedMesh(wall, idx, wallMat, target));
      });
    });

    // Manual faces: counted in the roof area, so shown in 3D too (UX-009),
    // as neutral planes of their pitch from the lowest eave.
    const eaves = project.parts.flatMap((p) => p.edges.map((e) => e.eave_height));
    const faceBase = eaves.length ? minOf(eaves) : presets.eave_height;
    const manualMat = new THREE.MeshStandardMaterial({ color: token("--scene-wall"), roughness: 0.9, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -1 });
    (project.manual_faces ?? []).forEach((f, index) => {
      const poly = manualFacePoly(f.points, f.pitch_deg, faceBase);
      if (!poly || planArea(f.points) < 1e-6) return;
      const target: PlanTarget = { type: "item", item: { kind: "face", index } };
      content.add(selectable(polyMesh(poly, [], manualMat, target), itemKey(target.item), selObjMat));
    });

    // A non-convex opening stops the whole roof calculation (warned in the editor).
    const holes = (project.roof_openings ?? [])
      .map((c, index) => ({ index, corners: c.corners, area: planArea(c.corners) }))
      .filter((h) => h.corners.length >= 3 && h.area > 1e-6 && isConvex(h.corners));
    const dormerLines = project.dormers.map(dormerWallLines);

    if (result) {
      // Each dormer's wall lines with the plan box of its roof faces: the
      // walls drawn from those faces replace the calculation's gables there.
      const dormerPolys = result.parts.flatMap((rp) => rp.geometry.faces.filter((f) => isDormerFace(f.edge)).map((f) => f.polygon));
      const owners = dormerFaces(dormerLines, dormerPolys);
      const dormerOf = new Map(dormerPolys.map((poly, k) => [poly, owners[k]]));
      const facesOf: Poly3[][] = project.dormers.map(() => []);
      dormerPolys.forEach((poly, k) => {
        if (owners[k] >= 0 && poly.length >= 3) facesOf[owners[k]].push(poly);
      });
      const dormerWalls = dormerLines.map((lines, d) => ({ lines, box: planBox(facesOf[d]) }));
      result.parts.forEach((rp, pi) => {
        for (const f of rp.geometry.faces) {
          if (f.polygon.length < 3) continue;
          const plane = planeOf(f.polygon);
          const dormer = dormerOf.get(f.polygon) ?? -1;
          // Roof openings: a hole in the face when it lies wholly inside,
          // else a dark patch where it crosses the face.
          const cut: Poly3[] = [];
          if (plane) {
            for (const h of holes) {
              const inter = clipConvex(f.polygon.map((p) => ({ x: p[0], y: p[1] })), h.corners);
              const a = planArea(inter);
              if (a < 1e-4) continue;
              const lifted: Poly3 = inter.map((p) => [p.x, p.y, plane(p)]);
              const target: PlanTarget = { type: "item", item: { kind: "hole", index: h.index } };
              const key = itemKey(target.item);
              if (Math.abs(a - h.area) < 1e-4) {
                cut.push(lifted);
                // The opening's lining, 15 cm down from the roof surface.
                lifted.forEach((p, k) => {
                  const q = lifted[(k + 1) % lifted.length];
                  content.add(selectable(quad([p, q, [q[0], q[1], q[2] - 0.15], [p[0], p[1], p[2] - 0.15]], holeMat, target), key, selObjMat));
                });
                // Closed at the bottom, so the hole reads as an opening and
                // not as a view of the underside of the far roof face.
                content.add(selectable(polyMesh(lifted.map((p) => [p[0], p[1], p[2] - 0.15]), [], holeMat, target), key, selObjMat));
              } else {
                content.add(selectable(polyMesh(lifted, [], holeMat, target), key, selObjMat));
              }
            }
          }
          const target: PlanTarget = dormer >= 0 ? { type: "item", item: { kind: "dormer", index: dormer } } : { type: "edge", part: pi, edge: f.edge };
          const faceMesh = polyMesh(f.polygon, cut, faceMat(f.material), isDormerFace(f.edge) && dormer < 0 ? undefined : target);
          content.add(dormer >= 0 ? selectable(faceMesh, itemKey({ kind: "dormer", index: dormer }), selDormerMat) : selectable(faceMesh, edgeKey(pi, f.edge), selMat));

          // Dormer cheeks and front: walls hanging from the dormer roof's
          // edges on its wall lines down to the roof it stands on.
          if (dormer >= 0) {
            const dormerKey = itemKey({ kind: "dormer", index: dormer });
            f.polygon.forEach((p, k) => {
              const q = f.polygon[(k + 1) % f.polygon.length];
              if (!onWallLine(dormerLines[dormer], p, q)) return;
              const zp = hostHeightAt(result, { x: p[0], y: p[1] });
              const zq = hostHeightAt(result, { x: q[0], y: q[1] });
              if (zp === null || zq === null || (p[2] - zp < 0.01 && q[2] - zq < 0.01)) return;
              content.add(selectable(quad([p, q, [q[0], q[1], Math.min(zq, q[2])], [p[0], p[1], Math.min(zp, p[2])]], wallMat, { type: "item", item: { kind: "dormer", index: dormer } }), dormerKey, selWallMat));
            });
          }
        }
        for (const poly of rp.geometry.gables) {
          if (coveredByDormer(poly, dormerWalls)) continue;
          // The wall under it is drawn up to the roof already.
          if ((walls[pi] ?? []).some((w) => gableShownByWall(poly, w.wall, w.inward, w.overhang))) continue;
          // Triangulated in the wall plane (scene3d.wallTriangles, tested).
          const idx = wallTriangles(poly);
          if (idx) content.add(indexedMesh(poly, idx, wallMat));
        }
        // Roof lines, grouped by kind, a few px wide so each line code reads
        // against the roof like in the plan.
        const byKind = new Map<string, number[]>();
        rp.geometry.lines.forEach((l, index) => pickLines.push({ ref: { part: pi, index }, a: v3(l.a), b: v3(l.b) }));
        for (const l of rp.geometry.lines) {
          const tok = LINE_TOKENS[l.kind] ?? "--text-2";
          const a = v3(l.a);
          const b = v3(l.b);
          if (!byKind.has(tok)) byKind.set(tok, []);
          byKind.get(tok)!.push(a.x, a.y, a.z, b.x, b.y, b.z);
        }
        for (const [tok, pos] of byKind) {
          const g = new LineSegmentsGeometry().setPositions(pos);
          const mat = new LineMaterial({ color: token(tok).getHex(), linewidth: LINE_PX });
          mat.resolution.set(host.clientWidth, host.clientHeight);
          lineMats.push(mat);
          const ls = new LineSegments2(g, mat);
          // Lines are not pickable: a click goes to the face under them.
          ls.raycast = () => {};
          content.add(ls);
        }
      });
    }

    // Chimneys: a brick prism from inside the roof up to its top, with a cap.
    project.chimneys.forEach((c, index) => {
      if (c.corners.length < 3) return;
      const target: PlanTarget = { type: "item", item: { kind: "chimney", index } };
      const { bottom, top } = chimneyTop(c, (p) => hostHeightAt(result, p));
      const key = itemKey(target.item);
      content.add(selectable(prism(c.corners, bottom, top - 0.08, brickMat, target), key, selObjMat));
      const cx = c.corners.reduce((s, p) => s + p.x, 0) / c.corners.length;
      const cy = c.corners.reduce((s, p) => s + p.y, 0) / c.corners.length;
      const cap = c.corners.map((p) => {
        const l = Math.hypot(p.x - cx, p.y - cy) || 1;
        return { x: p.x + ((p.x - cx) / l) * 0.05, y: p.y + ((p.y - cy) / l) * 0.05 };
      });
      content.add(selectable(prism(cap, top - 0.08, top, capMat, target), key, selObjMat));
    });

    // Towers: each tier as the band between its rings, the flat top, and the
    // shaft from where it leaves the roof (or the ground) up to the tower's
    // roof (core `report::tower_report`), in the roof's material colours.
    (project.towers ?? []).forEach((_, index) => {
      const rep = result?.towers?.[index];
      const r = rep?.result;
      if (!r) return;
      const target: PlanTarget = { type: "item", item: { kind: "tower", index } };
      const key = itemKey(target.item);
      for (const tier of r.tiers) {
        for (let k = 0; k + 1 < tier.rings.length; k++) {
          const m = bandMesh(tier.rings[k], tier.rings[k + 1], faceMat(tier.material), target);
          if (m) content.add(selectable(m, key, selDormerMat));
        }
      }
      if (r.cap && r.cap.ring.length >= 3) content.add(selectable(polyMesh(r.cap.ring, [], faceMat(r.cap.material), target), key, selDormerMat));
      // The shaft stands on its own outline up to the shaft's top (where the
      // tower roof starts), never flared out to an overhang's eave, which
      // lies wider and lower (audit r3 UX-002; lessons 2026-11-14).
      const foot = rep.shaft?.bottom ?? [];
      const shaftTop = project.towers?.[index]?.base_height ?? r.tiers[0]?.bottom_height;
      if (foot.length >= 3 && shaftTop !== undefined) {
        const top = foot.map((p) => [p[0], p[1], Math.max(p[2], shaftTop)] as [number, number, number]);
        const m = bandMesh(foot, top, wallMat, target);
        if (m) content.add(selectable(m, key, selWallMat));
      }
    });

    // Roof windows: a frame box standing 9 cm proud of the roof face under
    // the anchor, in the frame colour, with glowing glass inset 7 cm, so a
    // window stands out from the roof and from roof openings at any angle.
    (project.windows ?? []).forEach((w, index) => {
      if (!result) return;
      const anchor = { x: w.x + 1e-3, y: w.y + 1e-3 };
      const z0 = hostHeightAt(result, anchor);
      const s = slopeAt(result, anchor);
      if (z0 === null || !s) return;
      const target: PlanTarget = { type: "item", item: { kind: "window", index } };
      const frameOf = <M extends THREE.Mesh>(m: M) => selectable(m, itemKey(target.item), selObjMat);
      const lift = (p: Point2, up: number): [number, number, number] => [p.x, p.y, z0 + s.tan * ((p.x - w.x) * s.up.x + (p.y - w.y) * s.up.y) + up];
      const outline = windowOutline(result, w);
      const base = outline.map((p) => lift(p, -0.02));
      const top = outline.map((p) => lift(p, WINDOW_PROUD));
      content.add(frameOf(quad(top, frameMat, target)));
      top.forEach((p, k) => {
        const q = top[(k + 1) % 4];
        content.add(frameOf(quad([base[k], base[(k + 1) % 4], q, p], frameMat, target)));
      });
      const [a, b, , d] = top;
      const U = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
      const V = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
      const iu = Math.min(0.4, WINDOW_FRAME / (Math.hypot(...U) || 1));
      const iv = Math.min(0.4, WINDOW_FRAME / (Math.hypot(...V) || 1));
      const at = (su: number, sv: number): [number, number, number] =>
        [0, 1, 2].map((i) => a[i] + U[i] * su + V[i] * sv + (i === 2 ? 0.012 : 0)) as [number, number, number];
      content.add(quad([at(iu, iv), at(1 - iu, iv), at(1 - iu, 1 - iv), at(iu, 1 - iv)], glassMat, target));
    });

    builtMats = [...matByToken.values(), selMat, wallMat, selDormerMat, selWallMat, brickMat, capMat, frameMat, glassMat, holeMat, selObjMat, manualMat];
    scene.add(content);
    highlight();
    // How often the scene was built, for the guard of UI-602.
    host.dataset.builds = String(+(host.dataset.builds ?? 0) + 1);
    if (result && (!framed || growsPastFrame())) frame();
    // Not tracked: a new highlight redraws the marks only (the effect below).
    untrack(drawMarks);
  }

  /** Draws the highlighted lines: amber over a dark edge, on top of the roof. */
  function drawMarks() {
    if (!scene) return;
    scene.remove(marks);
    marks.traverse((o) => {
      const m = o as THREE.Mesh;
      m.geometry?.dispose();
      (m.material as THREE.Material | undefined)?.dispose?.();
    });
    marks = new THREE.Group();
    const pos: number[] = [];
    for (const m of lineMarks) {
      const l = pickLines.find((p) => p.ref.part === m.part && p.ref.index === m.index);
      if (l) pos.push(l.a.x, l.a.y, l.a.z, l.b.x, l.b.y, l.b.z);
    }
    if (pos.length) {
      for (const [tok, px, order] of [["--line-hl-edge", LINE_PX + 4.5, 10], ["--line-hl", LINE_PX + 1.5, 11]] as const) {
        const mat = new LineMaterial({ color: token(tok).getHex(), linewidth: px, depthTest: false });
        mat.resolution.set(host.clientWidth, host.clientHeight);
        const ls = new LineSegments2(new LineSegmentsGeometry().setPositions(pos), mat);
        ls.renderOrder = order;
        ls.raycast = () => {};
        marks.add(ls);
      }
    }
    scene.add(marks);
  }

  /**
   * The roof line under the pointer: the nearest within PICK_PX on screen
   * that no roof face hides (a face hit nearer than the line's point by
   * more than a few cm is in front of it).
   */
  function lineAt(clientX: number, clientY: number, el: HTMLCanvasElement, ray: THREE.Raycaster): LineRef | null {
    if (!pickLines.length) return null;
    const r = el.getBoundingClientRect();
    const px = clientX - r.left;
    const py = clientY - r.top;
    const toScreen = (v: THREE.Vector3) => {
      const p = v.clone().project(camera);
      return { x: ((p.x + 1) / 2) * r.width, y: ((1 - p.y) / 2) * r.height, z: p.z };
    };
    let best: { ref: LineRef; d: number; t: number; l: (typeof pickLines)[number] } | null = null;
    for (const l of pickLines) {
      const a = toScreen(l.a);
      const b = toScreen(l.b);
      if (a.z > 1 || b.z > 1) continue;
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const len2 = dx * dx + dy * dy;
      const t = len2 < 1e-9 ? 0 : Math.min(1, Math.max(0, ((px - a.x) * dx + (py - a.y) * dy) / len2));
      const d = Math.hypot(px - (a.x + dx * t), py - (a.y + dy * t));
      if (d <= PICK_PX && (!best || d < best.d)) best = { ref: l.ref, d, t, l };
    }
    if (!best) return null;
    ray.setFromCamera(new THREE.Vector2((px / r.width) * 2 - 1, -(py / r.height) * 2 + 1), camera);
    const face = ray.intersectObjects(content.children, false).find((h) => h.object.userData.target);
    const at = best.l.a.clone().lerp(best.l.b, best.t);
    if (face && face.distance < camera.position.distanceTo(at) - 0.15) return null;
    return best.ref;
  }

  /** True when the built scene reaches outside the extent the camera was framed for. */
  function growsPastFrame(): boolean {
    const box = new THREE.Box3().setFromObject(content);
    return !box.isEmpty() && outgrows(framedFor, extentOf(box));
  }

  /**
   * Camera directions of DACAD's views (Ansicht › Neue Vorder-, Hinter-,
   * linke / rechte Seiten-, Grundrissansicht) in three.js axes: the front
   * view looks north, from the plan's -y side.
   */
  const VIEWS = {
    iso: [0.9, 0.75, 1.1],
    front: [0, 0.06, 1],
    back: [0, 0.06, -1],
    left: [-1, 0.06, 0],
    right: [1, 0.06, 0],
    top: [0, 1, 0.0001],
  } as const;
  type View = keyof typeof VIEWS;
  let view = $state<View>("iso");

  function frame(v: View = view) {
    view = v;
    const box = new THREE.Box3().setFromObject(content);
    if (box.isEmpty()) return;
    const c = box.getCenter(new THREE.Vector3());
    const size = box.getSize(new THREE.Vector3()).length();
    controls.target.copy(c);
    // Distance at which the bounding sphere fits the vertical field of view.
    const fov = (camera.fov * Math.PI) / 180;
    const dist = (size * 0.6) / Math.tan(fov / 2) / Math.min(1, camera.aspect);
    const dir = new THREE.Vector3(...VIEWS[v]).normalize();
    camera.position.copy(c).addScaledVector(dir, dist);
    camera.near = size / 100;
    camera.far = size * 20;
    camera.updateProjectionMatrix();
    controls.update();
    framed = true;
    framedFor = extentOf(box);
    // The framed plan extent (x0, y0, x1, y1), for tests of what the view shows.
    host.dataset.frame = [box.min.x, -box.max.z, box.max.x, -box.min.z].map((v) => v.toFixed(2)).join(",");
  }

  /**
   * The view as a PNG (bug report). Rendered and read in the same task: the
   * canvas keeps no drawing buffer between frames. `no_webgl` without a
   * renderer, `failed` when the canvas gives no picture.
   */
  export function snapshotPng(): Promise<{ png: Uint8Array } | { reason: string }> {
    return new Promise((resolve) => {
      try {
        if (!renderer) return resolve({ reason: "no_webgl" });
        renderer.render(scene, camera);
        renderer.domElement.toBlob(async (blob) => {
          try {
            resolve(blob ? { png: new Uint8Array(await blob.arrayBuffer()) } : { reason: "failed" });
          } catch {
            resolve({ reason: "failed" });
          }
        }, "image/png");
      } catch {
        resolve({ reason: "failed" });
      }
    });
  }

  onMount(() => {
    renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    renderer.setPixelRatio(window.devicePixelRatio);
    host.appendChild(renderer.domElement);
    scene = new THREE.Scene();
    camera = new THREE.PerspectiveCamera(40, 1, 0.1, 1000);
    controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.maxPolarAngle = Math.PI * 0.495;

    // Soft sky plus a stronger sun, so roof planes facing different ways
    // get clearly different shades.
    scene.add(new THREE.HemisphereLight(0xffffff, 0x8899aa, 1.1));
    const sun = new THREE.DirectionalLight(0xffffff, 2.8);
    sun.position.set(-25, 45, 35);
    scene.add(sun);
    const ground = new THREE.Mesh(
      new THREE.CircleGeometry(200, 64),
      (groundMat = new THREE.MeshStandardMaterial({ color: token("--scene-ground"), roughness: 1 })),
    );
    ground.rotation.x = -Math.PI / 2;
    ground.position.y = -0.01;
    scene.add(ground);

    const resize = () => {
      const w = host.clientWidth;
      const h = host.clientHeight;
      renderer.setSize(w, h);
      camera.aspect = w / Math.max(h, 1);
      camera.updateProjectionMatrix();
      for (const m of lineMats) m.resolution.set(w, h);
      marks.traverse((o) => {
        const m = (o as THREE.Mesh).material;
        if (m instanceof LineMaterial) m.resolution.set(w, h);
      });
    };
    const ro = new ResizeObserver(resize);
    ro.observe(host);
    resize();
    // The first build comes from the rebuild effect below, which runs after
    // this one; building here as well drew a large job twice on opening.

    // Click (no orbit or pan in between) picks what is under the pointer:
    // left selects it, right (or Ctrl+click) opens its menu.
    const el = renderer.domElement;
    const ray = new THREE.Raycaster();
    let press: { x: number; y: number; button: number } | null = null;
    const hit = (e: PointerEvent) => {
      const r = el.getBoundingClientRect();
      ray.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1), camera);
      const first = ray.intersectObjects(content.children, false).find((h) => h.object.userData.target);
      if (!first) return null;
      return { target: first.object.userData.target as PlanTarget, world: { x: +first.point.x.toFixed(3), y: +(-first.point.z).toFixed(3) } };
    };
    const down = (e: PointerEvent) => {
      press = { x: e.clientX, y: e.clientY, button: e.button === 0 && e.ctrlKey ? 2 : e.button };
    };
    const up = (e: PointerEvent) => {
      if (!press || Math.hypot(e.clientX - press.x, e.clientY - press.y) > 4) return (press = null);
      const b = press.button;
      press = null;
      if (b === 0) {
        const line = lineAt(e.clientX, e.clientY, el, ray);
        if (line) return onlinepick?.(line);
      }
      const h = hit(e);
      if (b === 0 && h) onpick?.(h.target);
      else if (b === 2) {
        // Nothing hit: the point on the ground under the pointer.
        const g = ray.ray.intersectPlane(new THREE.Plane(new THREE.Vector3(0, 1, 0), 0), new THREE.Vector3());
        const world = h?.world ?? (g ? { x: +g.x.toFixed(3), y: +(-g.z).toFixed(3) } : { x: 0, y: 0 });
        oncontext?.(h?.target ?? { type: "canvas" }, { x: e.clientX, y: e.clientY }, world);
      }
    };
    const noMenu = (e: Event) => e.preventDefault();
    // The roof line under the pointer, reported when it changes; none while
    // a button is held (orbiting).
    let hovered: LineRef | null = null;
    const move = (e: PointerEvent) => {
      const line = e.buttons ? null : lineAt(e.clientX, e.clientY, el, ray);
      if (line?.part === hovered?.part && line?.index === hovered?.index) return;
      hovered = line;
      el.style.cursor = line ? "pointer" : "";
      onlinehover?.(line);
    };
    const leave = () => {
      if (hovered) onlinehover?.(null);
      hovered = null;
      el.style.cursor = "";
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerleave", leave);
    // A double-click on a dormer, chimney, window or opening opens its properties.
    const dbl = (e: MouseEvent) => {
      const h = hit(e as PointerEvent);
      if (h?.target.type === "item") onitemdbl?.(h.target.item);
    };
    el.addEventListener("dblclick", dbl);
    el.addEventListener("pointerdown", down, true);
    el.addEventListener("pointerup", up, true);
    el.addEventListener("contextmenu", noMenu);

    let raf = 0;
    const loop = () => {
      controls.update();
      renderer.render(scene, camera);
      raf = requestAnimationFrame(loop);
    };
    loop();
    return () => {
      cancelAnimationFrame(raf);
      el.removeEventListener("pointerdown", down, true);
      el.removeEventListener("pointerup", up, true);
      el.removeEventListener("contextmenu", noMenu);
      el.removeEventListener("dblclick", dbl);
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerleave", leave);
      ro.disconnect();
      controls.dispose();
      releaseRenderer(renderer);
    };
  });

  $effect(() => {
    // Rebuild when the job, its roof or the theme changes; never for the selection.
    void plainProject;
    void plainResult;
    void heights;
    void crossingsOf;
    void ui.dark;
    untrack(build);
  });
  $effect(() => {
    // The selection only recolours (UI-602).
    void selection?.part;
    void selection?.edge;
    void item?.kind;
    void item?.index;
    untrack(highlight);
  });

  $effect(() => {
    // Highlight only: the scene stays as it is.
    void lineMarks;
    drawMarks();
  });
</script>

<div class="host" bind:this={host}>
  <div class="views" role="radiogroup" use:radiogroup use:hscroll aria-label={t("view.title")}>
    {#each Object.keys(VIEWS) as v}
      <button class:on={view === v} role="radio" aria-checked={view === v} onclick={() => frame(v as View)} title={t(`view.${v}Hint`)}>{t(`view.${v}`)}</button>
    {/each}
  </div>
  <button class="fit icon-btn" title={t("view.fitHint")} aria-label={t("view.fit")} onclick={() => frame()}>
    <Icon name="fit" size={18} />
  </button>
</div>

<style>
  .host {
    position: relative;
    width: 100%;
    height: 100%;
    background: linear-gradient(180deg, color-mix(in srgb, var(--focus) 8%, var(--surface)) 0%, var(--surface) 70%);
    overflow: hidden;
    container-type: inline-size;
  }
  .host :global(canvas) {
    display: block;
  }
  .views {
    position: absolute;
    left: 50%;
    bottom: 10px;
    transform: translateX(-50%);
    z-index: 2;
    display: flex;
    border: 1px solid var(--border);
    border-radius: 8px;
    overflow: hidden;
    background: var(--surface);
  }
  .views button {
    padding: 4px 9px;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font-size: 12px;
    cursor: pointer;
    white-space: nowrap;
  }
  .views button + button {
    border-left: 1px solid var(--border);
  }
  .views button.on {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }
  .fit {
    position: absolute;
    right: 10px;
    top: 10px;
    z-index: 2;
    background: var(--surface);
    border: 1px solid var(--border);
  }
  /* Small 3D view (half-screen split): view buttons stay inside the view; when
     they still do not fit, the strip scrolls with the wheel and shows its thin
     scrollbar (UI-002). */
  @container (max-width: 420px) {
    .views {
      max-width: calc(100% - 16px);
      overflow-x: auto;
    }
    .views button {
      padding: 4px 6px;
      font-size: 11px;
    }
  }
</style>
