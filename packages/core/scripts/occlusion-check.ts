/* Independent verification of occlusion by random sampling.
   visibleArea() computes geometrically; this script estimates the same by
   shooting points. If the two diverge, something is wrong. */
import { visibleArea } from '../src/polygon-clip.ts';
import { pointInPolygon, signedArea, type Point } from '../src/geom2d.ts';

// mulberry32 — unlike a plain LCG, consecutive pairs do not land on a grid,
// so area sampling is not systematically biased.
let seed = 424242;
const rnd = () => {
  seed |= 0; seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

const rect = (): Point[] => {
  const x = rnd() * 20 - 10, y = rnd() * 20 - 10;
  const w = 2 + rnd() * 12, h = 2 + rnd() * 12;
  return [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
};
const lshape = (): Point[] => {
  const x = rnd() * 10 - 5, y = rnd() * 10 - 5;
  const a = 4 + rnd() * 8, b = 4 + rnd() * 8, c = 1 + rnd() * 3, d = 1 + rnd() * 3;
  return [[x, y], [x + a, y], [x + a, y + d], [x + c, y + d], [x + c, y + b], [x, y + b]];
};

const SAMPLES = 200_000;
let worst = 0, worstCase = '';
const RUNS = 300;

for (let r = 0; r < RUNS; r++) {
  const subject = r % 3 === 0 ? lshape() : rect();
  const k = 1 + Math.floor(rnd() * 3);
  const occ: Point[][] = Array.from({ length: k }, () => (rnd() < 0.5 ? rect() : lshape()));

  const exact = visibleArea(subject, occ);

  // Monte Carlo over the subject's bounding box.
  const xs = subject.map(p => p[0]), ys = subject.map(p => p[1]);
  const x0 = Math.min(...xs), x1 = Math.max(...xs);
  const y0 = Math.min(...ys), y1 = Math.max(...ys);
  const boxArea = (x1 - x0) * (y1 - y0);
  let hits = 0;
  for (let i = 0; i < SAMPLES; i++) {
    const p: Point = [x0 + rnd() * (x1 - x0), y0 + rnd() * (y1 - y0)];
    if (!pointInPolygon(p, subject)) continue;
    if (occ.some(o => pointInPolygon(p, o))) continue;
    hits++;
  }
  const mc = (hits / SAMPLES) * boxArea;
  const total = Math.abs(signedArea(subject));
  const diff = Math.abs(exact - mc) / Math.max(1, total);
  if (diff > worst) { worst = diff; worstCase = `exact ${exact.toFixed(3)} vs sampled ${mc.toFixed(3)}\n  subject=${JSON.stringify(subject)}\n  occ=${JSON.stringify(occ)}`; }
}
console.log(`compared ${RUNS} random layouts, ${SAMPLES.toLocaleString('en')} samples each`);
console.log(`largest relative deviation: ${(100 * worst).toFixed(3)} %`);
console.log(`  ${worstCase}`);
console.log(worst < 0.01 ? '\n✓ the geometric computation agrees with sampling' : '\n✗ THEY DIVERGE');
