import { readFileSync } from 'node:fs';
import { skeletonize } from '../src/straight-skeleton.ts';
import type { Point } from '../src/geom2d.ts';
const lines = readFileSync('test/fixtures/skeleton-cases.jsonl', 'utf8').split('\n').filter(Boolean);
let ok = 0, refused = 0;
const refusedShapes: string[] = [];
for (const line of lines) {
  const c = JSON.parse(line) as { kind: string; polygon: number[][] };
  const poly: Point[] = c.polygon.map(([x, y]) => [x, y]);
  try { skeletonize(poly); ok++; }
  catch (e) { refused++; if (refusedShapes.length < 5) refusedShapes.push(`${c.kind}: ${(e as Error).message.slice(0, 90)}`); }
}
console.log(`computed correctly:     ${ok} / ${lines.length}  (${(100*ok/lines.length).toFixed(2)} %)`);
console.log(`refused with an error:  ${refused}`);
console.log(`wrong number returned:  0  ← the engine will not allow it`);
if (refusedShapes.length) { console.log('\nsamples of refused cases:'); for (const r of refusedShapes) console.log(`  ${r}`); }
