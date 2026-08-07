import { calculate } from '../src/index.ts';
import { measureRoof } from '../src/roof-measures.ts';
import type { Point } from '../src/geom2d.ts';
const RECT = (L:number,W:number): Point[] => [[0,0],[L,0],[L,W],[0,W]];
const rel = (g:number,w:number)=> Math.abs(w)<1e-12 ? (Math.abs(g)<1e-9?0:Infinity) : Math.abs(g-w)/Math.abs(w);
let worst = 0, worstWhat = '';
const cases: [number,number,number][] = [];
for (const L of [8,12,15,20,30,9.4,41.7]) for (const W of [5,8,9,11,15,6.3]) for (const p of [10,17,25,35,45,52,70]) if (L>=W) cases.push([L,W,p]);
const GABLE_ENDS = ['eave','gable','eave','gable'] as const;
let checks = 0;
for (const [L,W,p] of cases) {
  const eh = calculate({type:'hip',lengthM:L,widthM:W,pitchDeg:p});
  const mh = measureRoof(RECT(L,W), p);
  const eg = calculate({type:'gable',lengthM:L,widthM:W,pitchDeg:p});
  const mg = measureRoof(RECT(L,W), p, GABLE_ENDS as any);
  const rows: [string,number,number][] = [
    ['hip area',mh.totalAreaM2,eh.totalAreaM2],
    ['hip ridge',mh.ridgeLengthM,eh.ridgeLengthM],
    ['hip hips',mh.hipLengthM,eh.hipLengthM],
    ['hip eave',mh.eavesPerimeterM,eh.eavesPerimeterM],
    ['hip height',mh.apexHeightM,eh.apexHeightM],
    ['gable area',mg.totalAreaM2,eg.totalAreaM2],
    ['gable ridge',mg.ridgeLengthM,eg.ridgeLengthM],
    ['gable eave',mg.eavesPerimeterM,eg.eavesPerimeterM],
    ['gable height',mg.apexHeightM,eg.apexHeightM],
    ['gable rakes',mg.rakeLengthM,eg.rakeLeftM+eg.rakeRightM],
  ];
  for (const [what, g, w] of rows) {
    checks++;
    const d = rel(g,w);
    if (d > worst) { worst = d; worstWhat = `${what} u ${L}×${W}@${p}°: vzorec ${w.toFixed(9)}, osnova ${g.toFixed(9)}`; }
  }
}
console.log(`compared ${cases.length} rectangles, ${checks} checks (hip and gable)`);
console.log(`largest relative deviation: ${(100*worst).toExponential(3)} %`);
console.log(`  ${worstWhat}`);
console.log(worst < 1e-9 ? '\n✓ agreement at machine precision' : worst < 0.001 ? '\n✓ within 0,1 %' : '\n✗ mimo toleranci');
