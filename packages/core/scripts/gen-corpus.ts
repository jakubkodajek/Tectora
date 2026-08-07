/* Generates a corpus of random polygons for the bulk skeleton verification.
 *
 *   node scripts/gen-corpus.ts 10000
 *
 * Output: test/fixtures/skeleton-cases.jsonl (one case per line). The file is
 * large and does not belong in git — it is generated on demand.
 *
 * NO reference skeleton is stored. What the corpus test asserts is that the
 * engine either satisfies its own DEFINITION or refuses honestly, and that is
 * checked by the self-check inside `skeletonize`. Agreement with a foreign
 * implementation proves nothing here: the one we used to compare against
 * produced 192 invalid nodes on this very corpus while we produced none.
 *
 * The generator is deterministic — the same seed gives the same corpus, so a
 * regression is reproducible.
 */

import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const OUT = join(here, '..', 'test', 'fixtures', 'skeleton-cases.jsonl');
const SEED = 20260804;

type Point = [number, number];
type Case = { kind: string; polygon: Point[] };

/**
 * mulberry32 — a small deterministic generator. Unlike a plain LCG,
 * consecutive values do not fall on a lattice, so the shapes it produces are
 * not systematically biased.
 */
function rng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const round = (n: number): number => Math.round(n * 1000) / 1000;

/**
 * Convex polygon: evenly spaced angles with jitter, random radii.
 *
 * The angles are spaced rather than drawn independently on purpose — two
 * independent draws land close together often enough to produce a spike or a
 * near-zero-length edge, which is a degenerate input, not a building.
 */
function convex(r: () => number): Point[] {
  const n = 3 + Math.floor(r() * 7);
  const step = (2 * Math.PI) / n;
  return Array.from({ length: n }, (_, i) => {
    // Jitter stays well inside the slot, so the order never flips.
    const a = i * step + (r() - 0.5) * step * 0.6;
    const rad = 6 + r() * 14;
    return [round(Math.cos(a) * rad), round(Math.sin(a) * rad)] as Point;
  });
}

/**
 * Star-shaped polygon: angles are evenly spaced, radii vary. Always simple,
 * and reliably non-convex — which is where implementations tend to break.
 */
function star(r: () => number): Point[] {
  const n = 4 + Math.floor(r() * 8);
  return Array.from({ length: n }, (_, i) => {
    const a = (2 * Math.PI * i) / n;
    const rad = 3 + r() * 15;
    return [round(Math.cos(a) * rad), round(Math.sin(a) * rad)] as Point;
  });
}

/**
 * Rectilinear polygon: a base strip with rectangular teeth rising from its
 * TOP edge. These are the real buildings — an L, T, U or comb footprint.
 * Axis-aligned geometry is where exact arithmetic matters most.
 *
 * The teeth must grow out of the top edge, not out of the bottom one. Growing
 * them from the bottom makes the returning top edge cut straight through
 * them, and the polygon intersects itself.
 */
function rectilinear(r: () => number): Point[] {
  const teeth = 1 + Math.floor(r() * 4);
  const w = 2 + Math.floor(r() * 4);
  const gap = 2 + Math.floor(r() * 3);
  const base = 3 + Math.floor(r() * 5);
  const length = gap + teeth * (w + gap);

  // Top profile left to right: each tooth is up, across, down.
  const top: Point[] = [];
  let x = gap;
  for (let i = 0; i < teeth; i++) {
    const h = 2 + Math.floor(r() * 6);
    top.push([x, base], [x, base + h], [x + w, base + h], [x + w, base]);
    x += w + gap;
  }

  // CCW: along the bottom, up the right side, then the top right to left.
  return [
    [0, 0],
    [length, 0],
    [length, base],
    ...[...top].reverse(),
    [0, base],
  ];
}

/** A rectilinear shape rotated by an arbitrary angle — no axis to lean on. */
function rotated(r: () => number): Point[] {
  const a = r() * 2 * Math.PI;
  const c = Math.cos(a);
  const s = Math.sin(a);
  return rectilinear(r).map(
    ([x, y]) => [round(x * c - y * s), round(x * s + y * c)] as Point,
  );
}

const KINDS: [string, (r: () => number) => Point[]][] = [
  ['convex', convex],
  ['star', star],
  ['rectilinear', rectilinear],
  ['rotated', rotated],
];

const count = Number(process.argv[2] ?? 10000);
if (!Number.isInteger(count) || count < 1) {
  console.error('Usage: node scripts/gen-corpus.ts <count>');
  process.exit(1);
}

const r = rng(SEED);
const cases: Case[] = [];
for (let i = 0; i < count; i++) {
  const [kind, gen] = KINDS[i % KINDS.length];
  const polygon = gen(r);
  if (polygon.length < 3) continue;
  cases.push({ kind, polygon });
}

mkdirSync(dirname(OUT), { recursive: true });
writeFileSync(OUT, cases.map((c) => JSON.stringify(c)).join('\n') + '\n');

const byKind = new Map<string, number>();
for (const c of cases) byKind.set(c.kind, (byKind.get(c.kind) ?? 0) + 1);
console.log(`${cases.length} cases → ${OUT}`);
for (const [k, n] of byKind) console.log(`  ${k.padEnd(12)} ${n}`);
