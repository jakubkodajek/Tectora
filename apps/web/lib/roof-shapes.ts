/* Generated from the Tectora.dc.html design (screen 04, shape gallery).
   Do not edit by hand — re-run the extraction when the design changes.
   The label under each picture is not here: it is a translated string and
   lives in the dictionaries, keyed by `id`. */

/** Template identifier in the calculation engine (see docs/web/ENGINE.md §4.1). */
export type RoofShapeId =
  | 'shed'
  | 'gable'
  | 'hip'
  | 'half_hip'
  | 'pyramid'
  | 'dutch_gable'
  | 'mansard'
  | 'gambrel'
  | 'butterfly'
  | 'sawtooth'
  | 'turret'
  | 'flat';

export type RoofShape = {
  id: RoofShapeId;
  /** Body of the isometric SVG, viewBox 0 0 200 172. */
  svg: string;
};

export const ROOF_SHAPES: readonly RoofShape[] = [
  {
    id: 'shed',
    svg: '<polygon points="20,95 100,140 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 100,20 20,65" fill="#8B95A1" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <line x1="20" y1="65" x2="100" y2="20" stroke="#E11D48" stroke-width="2"/>',
  },
  {
    id: 'gable',
    svg: '<polygon points="20,95 100,140 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="20,95 60,87.5 140,42.5 100,50" fill="#6E7883" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,140 180,95 140,42.5 60,87.5" fill="#98A3AF" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,140 20,95 60,87.5" fill="var(--surface)" stroke="var(--line)" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="180,95 100,50 140,42.5" fill="var(--surface)" stroke="var(--line)" stroke-width="1.2" stroke-linejoin="round"/> <line x1="60" y1="87.5" x2="140" y2="42.5" stroke="#E11D48" stroke-width="2"/>',
  },
  {
    id: 'hip',
    svg: '<polygon points="20,95 100,140 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="20,95 84,74 116,56 100,50" fill="#6E7883" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,140 180,95 116,56 84,74" fill="#98A3AF" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,140 20,95 84,74" fill="#818C98" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="180,95 100,50 116,56" fill="#7B8590" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <line x1="84" y1="74" x2="116" y2="56" stroke="#E11D48" stroke-width="2"/>',
  },
  {
    id: 'half_hip',
    svg: '<polygon points="20,95 100,140 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="20,95 68,83 132,47 100,50" fill="#6E7883" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,140 180,95 132,47 68,83" fill="#98A3AF" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,140 71.2,109.8 48.8,97.2 20,95" fill="#818C98" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="71.2,109.8 48.8,97.2 68,83" fill="var(--surface)" stroke="var(--line)" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="180,95 151.2,64.8 128.8,52.2 100,50" fill="#7B8590" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="151.2,64.8 128.8,52.2 132,47" fill="var(--surface)" stroke="var(--line)" stroke-width="1.2" stroke-linejoin="round"/> <line x1="68" y1="83" x2="132" y2="47" stroke="#E11D48" stroke-width="2"/>',
  },
  {
    id: 'pyramid',
    svg: '<polygon points="20,95 100,140 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="20,95 100,50 100,61" fill="#6E7883" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="180,95 100,50 100,61" fill="#7B8590" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,140 20,95 100,61" fill="#8B95A1" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,140 180,95 100,61" fill="#A3AEBA" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <circle cx="100" cy="61" r="3" fill="#E11D48"/>',
  },
  {
    id: 'dutch_gable',
    svg: '<polygon points="20,95 100,140 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="20,95 84,74 140,42.5 100,50" fill="#6E7883" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,140 180,95 140,42.5 84,74" fill="#98A3AF" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,140 20,95 84,74" fill="#818C98" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="180,95 165.6,68.9 114.4,40.1 100,50" fill="#7B8590" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="165.6,68.9 114.4,40.1 140,42.5" fill="var(--surface)" stroke="var(--line)" stroke-width="1.2" stroke-linejoin="round"/> <line x1="84" y1="74" x2="140" y2="42.5" stroke="#E11D48" stroke-width="2"/>',
  },
  {
    id: 'mansard',
    svg: '<polygon points="20,95 100,140 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="20,95 39.2,75 100,40.8 100,50" fill="#68727D" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="39.2,75 100,40.8 127.2,47.7 72.8,78.3" fill="#7A848F" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="100,140 180,95 160.8,75 100,109.2" fill="#A3AEBA" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="100,109.2 160.8,75 127.2,47.7 72.8,78.3" fill="#909BA7" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="100,140 20,95 39.2,75 100,109.2" fill="#8B95A1" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="100,109.2 39.2,75 72.8,78.3" fill="#828D99" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="180,95 160.8,75 100,40.8 100,50" fill="#727C87" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <line x1="72.8" y1="78.3" x2="127.2" y2="47.7" stroke="#E11D48" stroke-width="2"/>',
  },
  {
    id: 'gambrel',
    svg: '<polygon points="20,95 100,140 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="20,95 29.6,80.4 109.6,35.4 100,50" fill="#68727D" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="29.6,80.4 109.6,35.4 140,40.5 60,85.5" fill="#7A848F" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="100,140 180,95 170.4,69.6 90.4,114.6" fill="#A3AEBA" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="90.4,114.6 170.4,69.6 140,40.5 60,85.5" fill="#909BA7" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="100,140 90.4,114.6 60,85.5 29.6,80.4 20,95" fill="var(--surface)" stroke="var(--line)" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="180,95 170.4,69.6 140,40.5 109.6,35.4 100,50" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2" stroke-linejoin="round"/> <line x1="60" y1="85.5" x2="140" y2="40.5" stroke="#E11D48" stroke-width="2"/>',
  },
  {
    id: 'butterfly',
    svg: '<polygon points="20,95 100,140 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="20,95 20,69 60,117.5 100,140" fill="var(--surface)" stroke="var(--line)" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="20,69 60,117.5 140,72.5 100,24" fill="#6E7883" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,114 180,69 140,72.5 60,117.5" fill="#9BA6B2" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <line x1="60" y1="117.5" x2="140" y2="72.5" stroke="#0D9488" stroke-width="2.2"/>',
  },
  {
    id: 'sawtooth',
    svg: '<polygon points="20,95 100,140 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,140 180,95 153.4,58 73.4,103" fill="#9BA6B2" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="73.4,103 153.4,58 153.4,80 73.4,125" fill="var(--surface)" stroke="var(--line)" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="73.4,125 153.4,80 126.6,43 46.6,88" fill="#9BA6B2" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="46.6,88 126.6,43 126.6,65 46.6,110" fill="var(--surface)" stroke="var(--line)" stroke-width="1.2" stroke-linejoin="round"/> <polygon points="46.6,110 126.6,65 100,28 20,73" fill="#9BA6B2" stroke="#55606B" stroke-width="1.2" stroke-linejoin="round"/>',
  },
  {
    id: 'turret',
    svg: '<polygon points="48.8,95 100,123.8 100,158 48.8,129" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,123.8 151.2,95 151.2,129 100,158" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="48.8,95 100,66.2 100,23" fill="#6E7883" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="151.2,95 100,66.2 100,23" fill="#7B8590" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,123.8 48.8,95 100,23" fill="#8B95A1" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="100,123.8 151.2,95 100,23" fill="#A3AEBA" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <circle cx="100" cy="23" r="3" fill="#E11D48"/>',
  },
  {
    id: 'flat',
    svg: '<polygon points="20,89 100,134 100,162 20,117" fill="var(--surface3)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="100,134 180,89 180,117 100,162" fill="var(--surface2)" stroke="var(--line)" stroke-width="1.2"/> <polygon points="20,89 100,134 180,89 100,44" fill="#9BA6B2" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round"/> <polygon points="20,82 100,127 180,82 100,37" fill="none" stroke="#55606B" stroke-width="1.3" stroke-linejoin="round" opacity=".55"/>',
  },
];

export function findShape(id: string): RoofShape | undefined {
  return ROOF_SHAPES.find((s) => s.id === id);
}
