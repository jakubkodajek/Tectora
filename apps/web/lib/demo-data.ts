/* Demo data for the project library.
   Temporary — Postgres replaces this once the backend exists (docs/web/SPEC.md §5).
   The project names and towns are sample data, not interface text. */

export type Project = {
  id: string;
  name: string;
  location: string | null;
  updatedAt: string;
  areaM2: number | null;
  /** Building footprints in model coordinates, for the card thumbnail. */
  footprints: [number, number][][];
  owner: 'me' | 'org' | 'shared';
};

export const DEMO_PROJECTS: Project[] = [
  {
    id: 'dum-novak',
    name: 'Dům Novák',
    location: 'Brno',
    updatedAt: '2026-06-12',
    areaM2: 116.95,
    footprints: [[[0, 0], [12, 0], [12, 8], [0, 8]]],
    owner: 'me',
  },
  {
    id: 'chata-telc',
    name: 'Chata Telč',
    location: 'Telč',
    updatedAt: '2026-05-03',
    areaM2: 92.4,
    footprints: [[[0, 0], [9, 0], [9, 7], [0, 7]]],
    owner: 'me',
  },
  {
    id: 'hala-kurim',
    name: 'Hala Kuřim',
    location: 'Kuřim',
    updatedAt: '2026-04-21',
    areaM2: 348.2,
    footprints: [[[0, 0], [24, 0], [24, 12], [0, 12]]],
    owner: 'org',
  },
  {
    id: 'pristavek-l',
    name: 'Přístavek do L',
    location: 'Židlochovice',
    updatedAt: '2026-04-02',
    areaM2: 134.6,
    footprints: [
      [
        [0, 0],
        [14, 0],
        [14, 6],
        [7, 6],
        [7, 11],
        [0, 11],
      ],
    ],
    owner: 'shared',
  },
  {
    id: 'dvojgaraz',
    name: 'Dvojgaráž Rousínov',
    location: 'Rousínov',
    updatedAt: '2026-03-18',
    areaM2: 61.8,
    footprints: [[[0, 0], [7, 0], [7, 6], [0, 6]]],
    owner: 'me',
  },
  {
    id: 'statek-vyskov',
    name: 'Statek Vyškov',
    location: 'Vyškov',
    updatedAt: '2026-02-27',
    areaM2: 502.1,
    footprints: [
      [[0, 0], [18, 0], [18, 9], [0, 9]],
      [[20, 0], [30, 0], [30, 9], [20, 9]],
    ],
    owner: 'org',
  },
];

/* Dates and numbers are not formatted here — `useI18n()` does it, because how
   a date reads depends on the chosen language, not on where the data came
   from. */
