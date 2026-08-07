import { skeletonize } from '../src/straight-skeleton.ts';
import { checkSkeleton } from '../test/invariants.ts';
const CASES: Record<string, [number, number][]> = {
  obdelnik: [[0,0],[12,0],[12,8],[0,8]],
  ctverec: [[0,0],[8,0],[8,8],[0,8]],
  petiuhelnik: [[0,0],[10,0],[12,6],[5,10],[-2,6]],
  L: [[0,0],[14,0],[14,6],[7,6],[7,11],[0,11]],
  T: [[0,0],[15,0],[15,5],[10,5],[10,12],[5,12],[5,5],[0,5]],
  U: [[0,0],[16,0],[16,10],[12,10],[12,4],[4,4],[4,10],[0,10]],
};
for (const [name, poly] of Object.entries(CASES)) {
  try {
    const sg = skeletonize(poly);
    const bad = checkSkeleton(sg, poly);
    console.log(`${name.padEnd(12)} nodes=${String(sg.nodes.length).padStart(2)} arcs=${String(sg.arcs.length).padStart(2)} ${bad.length === 0 ? 'OK' : 'ERRORS: ' + bad.length}`);
    for (const b of bad.slice(0, 3)) console.log(`    ${b.rule}: ${b.detail}`);
  } catch (e) {
    console.log(`${name.padEnd(12)} EXCEPTION: ${(e as Error).message}`);
  }
}
