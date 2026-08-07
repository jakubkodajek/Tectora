/* A probe into cases the corpus DOES NOT contain. */
import { skeletonize } from '../src/straight-skeleton.ts';
import type { Point } from '../src/geom2d.ts';

const reg = (n: number, r = 10): Point[] =>
  Array.from({ length: n }, (_, i) => {
    const a = (2 * Math.PI * i) / n;
    return [+(r * Math.cos(a)).toFixed(9), +(r * Math.sin(a)).toFixed(9)] as Point;
  });

const CASES: [string, Point[]][] = [
  ['square with a collinear point', [[0,0],[4,0],[8,0],[8,8],[0,8]]],
  ['rectangle, point mid-edge', [[0,0],[12,0],[12,4],[12,8],[0,8]]],
  ['perfect cross (plus)', [[4,0],[8,0],[8,4],[12,4],[12,8],[8,8],[8,12],[4,12],[4,8],[0,8],[0,4],[4,4]]],
  ['regular pentagon', reg(5)],
  ['regular hexagon', reg(6)],
  ['regular octagon', reg(8)],
  ['regular dodecagon', reg(12)],
  ['very thin rectangle 40×0.3', [[0,0],[40,0],[40,0.3],[0,0.3]]],
  ['millimetre scale 0.012×0.008', [[0,0],[0.012,0],[0.012,0.008],[0,0.008]]],
  ['kilometre scale 3000×2000', [[0,0],[3000,0],[3000,2000],[0,2000]]],
  ['translated far from the origin', [[1e6,1e6],[1e6+12,1e6],[1e6+12,1e6+8],[1e6,1e6+8]]],
  ['comb shape (6 teeth)', [[0,0],[24,0],[24,4],[20,4],[20,10],[16,10],[16,4],[12,4],[12,10],[8,10],[8,4],[4,4],[4,10],[0,10]]],
  ['square CW (reversed winding)', [[0,0],[0,8],[8,8],[8,0]]],
];

for (const [name, poly] of CASES) {
  const t0 = performance.now();
  try {
    const sg = skeletonize(poly);
    const ms = performance.now() - t0;
    console.log(`${name.padEnd(32)} OK   nodes=${String(sg.nodes.length).padStart(3)} arcs=${String(sg.arcs.length).padStart(3)}  ${ms.toFixed(1)} ms`);
  } catch (e) {
    console.log(`${name.padEnd(32)} REFUSED  ${(e as Error).message.slice(0, 72)}`);
  }
}

console.log('\n── performance by vertex count ──');
for (const n of [8, 16, 32, 64, 128]) {
  const poly = reg(n, 50);
  const t0 = performance.now();
  try { skeletonize(poly); } catch { /* we measure it either way */ }
  console.log(`  ${String(n).padStart(3)} vertices: ${(performance.now() - t0).toFixed(1)} ms`);
}
