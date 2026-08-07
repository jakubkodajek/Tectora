import { readFileSync } from 'node:fs';
import { skeletonize } from '../src/straight-skeleton.ts';
import { buildRoofFaces } from '../src/roof-faces.ts';
import type { Point } from '../src/geom2d.ts';

const CASES: Record<string, Point[]> = {
  obdelnik: [[0,0],[12,0],[12,8],[0,8]],
  ctverec: [[0,0],[8,0],[8,8],[0,8]],
  L: [[0,0],[14,0],[14,6],[7,6],[7,11],[0,11]],
  T: [[0,0],[15,0],[15,5],[10,5],[10,12],[5,12],[5,5],[0,5]],
  U: [[0,0],[16,0],[16,10],[12,10],[12,4],[4,4],[4,10],[0,10]],
  kriz: [[4,0],[8,0],[8,4],[12,4],[12,8],[8,8],[8,12],[4,12],[4,8],[0,8],[0,4],[4,4]],
};
for (const [name, poly] of Object.entries(CASES)) {
  try {
    const faces = buildRoofFaces(poly, skeletonize(poly), 35);
    const a3 = faces.reduce((s, f) => s + f.areaM2, 0);
    const plan = faces.reduce((s, f) => s + f.planAreaM2, 0);
    console.log(`${name.padEnd(10)} faces=${String(faces.length).padStart(2)}  plan=${plan.toFixed(3)} m²  roof=${a3.toFixed(3)} m²`);
  } catch (e) { console.log(`${name.padEnd(10)} ERROR: ${(e as Error).message}`); }
}
console.log('\n── korpus ──');
const lines = readFileSync('test/fixtures/skeleton-cases.jsonl','utf8').split('\n').filter(Boolean);
let ok=0, skelRef=0, faceRef=0;
for (const l of lines) {
  const poly: Point[] = (JSON.parse(l).polygon as number[][]).map(([x,y])=>[x,y]);
  let sg; try { sg = skeletonize(poly); } catch { skelRef++; continue; }
  try { buildRoofFaces(poly, sg, 35); ok++; } catch { faceRef++; }
}
console.log(`faces built: ${ok} / ${lines.length}   (skeleton refused ${skelRef}, faces refused ${faceRef})`);
