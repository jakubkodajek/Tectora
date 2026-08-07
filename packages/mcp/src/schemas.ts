/* Zod schemas for inputs and outputs.
 *
 * Inputs are `.strict()`, so a typo in a parameter name is an error rather
 * than silently ignored. Outputs are declared via `outputSchema` so a client
 * knows what it gets before it even calls the tool.
 */

import { z } from 'zod';
import { responseFormatField } from './format.ts';

export const point = z
  .tuple([z.number(), z.number()])
  .describe('A point [x, y] in metres.');

export const pitch = z
  .number()
  .min(1, 'Pitch must be at least 1°.')
  .max(89, 'Pitch must be at most 89°.')
  .describe('Roof pitch in degrees.');

/* ------------------------------------------------------------- inputs */

export const TemplateInput = z
  .object({
    template: z
      .enum(['shed', 'gable', 'hip', 'pyramid'])
      .describe('shed, gable, hip or pyramid roof.'),
    length_m: z.number().positive().describe('Longer footprint dimension in metres.'),
    width_m: z.number().positive().describe('Shorter footprint dimension in metres.'),
    pitch_deg: pitch,
    back_pitch_deg: pitch
      .optional()
      .describe('Gable roofs only: a different back-slope pitch (asymmetric roof).'),
    eave_overhang_m: z
      .number()
      .min(0)
      .optional()
      .describe('Eave overhang beyond the wall face, in metres. Defaults to 0.'),
    response_format: responseFormatField,
  })
  .strict();

export const FootprintInput = z
  .object({
    footprint: z
      .array(point)
      .min(3, 'A footprint needs at least three points.')
      .max(500, 'This footprint is unusually complex — is there a mistake in it?')
      .describe(
        'Vertices of the roof outline in order around the perimeter, e.g. ' +
          '[[0,0],[12,0],[12,8],[0,8]]. Do not repeat the last point.',
      ),
    pitch_deg: pitch,
    edge_types: z
      .array(z.enum(['eave', 'gable']))
      .optional()
      .describe(
        'Kind of every edge: eave or gable. Edge i runs from point i to point ' +
          'i+1. Omitted, every edge is an eave, i.e. a hip roof.',
      ),
    holes: z
      .array(z.array(point).min(3))
      .optional()
      .describe('Inner courtyards or atria, each as its own closed outline.'),
    edge_pitches_deg: z
      .array(pitch)
      .optional()
      .describe(
        'Pitch over each edge separately, for asymmetric roofs. Must have as ' +
          'many entries as the footprint has points.',
      ),
    response_format: responseFormatField,
  })
  .strict();

export const DesignInput = z
  .object({
    buildings: z
      .array(
        z
          .object({
            name: z.string().optional().describe('Label used in the output.'),
            footprint: z.array(point).min(3),
            pitch_deg: pitch,
            eave_height_m: z
              .number()
              .describe(
                'Eave height above ground in metres. Decides which roof ' +
                  'occludes which.',
              ),
          })
          .strict(),
      )
      .min(1)
      .max(50)
      .describe('The buildings of the project.'),
    response_format: responseFormatField,
  })
  .strict();

export const ListInput = z
  .object({
    scope: z
      .enum(['all', 'mine', 'org', 'shared'])
      .default('all')
      .describe(
        'all = everything, mine = my own, org = the organization\'s, ' +
          'shared = shared with me.',
      ),
    search: z
      .string()
      .max(200)
      .optional()
      .describe('Filter on name or location, case-insensitive.'),
    limit: z
      .number()
      .int()
      .min(1)
      .max(100)
      .default(25)
      .describe('How many projects to return.'),
    offset: z
      .number()
      .int()
      .min(0)
      .default(0)
      .describe('How many projects to skip. For the next page use next_offset.'),
    response_format: responseFormatField,
  })
  .strict();

export const GetInput = z
  .object({
    id: z.string().min(1).describe('Project identifier from the listing.'),
    response_format: responseFormatField,
  })
  .strict();

export const SaveInput = z
  .object({
    id: z
      .string()
      .optional()
      .describe('Omit for a new project; with it, an existing one is overwritten.'),
    name: z.string().min(1).max(200).describe('Project name.'),
    note: z.string().max(2000).optional(),
    location: z.string().max(200).optional().describe('Town or address.'),
    footprint: z.array(point).min(3),
    pitch_deg: pitch,
    edge_types: z.array(z.enum(['eave', 'gable'])).optional(),
    response_format: responseFormatField,
  })
  .strict();

export const ExportInput = z
  .object({
    id: z.string().min(1).describe('Project identifier from the listing.'),
    format: z
      .enum(['pdf', 'xlsx', 'csv', 'svg', 'tectora'])
      .default('xlsx')
      .describe(
        'pdf = one-page take-off with a plan drawing, to hand to a customer; ' +
          'xlsx = spreadsheet with live totals; csv = plain table; ' +
          'svg = the plan drawing on its own; ' +
          'tectora = the project itself including geometry.',
      ),
    response_format: responseFormatField,
  })
  .strict();

export const ExportOutput = {
  id: z.string(),
  name: z.string(),
  format: z.string(),
  url: z.string().describe('Download link. Requires the same sign-in as the app.'),
};

export const NoInput = z.object({ response_format: responseFormatField }).strict();

/* ------------------------------------------------------------ outputs */

/** The common shape of the quantities — every calculation tool returns it. */
export const measuresShape = {
  roof_area_m2: z.number().describe('True sloped area.'),
  plan_area_m2: z.number().describe('Horizontal projection.'),
  ridge_m: z.number(),
  hip_count: z.number().int(),
  hip_m: z.number(),
  valley_count: z.number().int(),
  valley_m: z.number(),
  eave_m: z.number().describe('Sum of eave edges; gables are not counted.'),
  rake_m: z.number().describe('Total rake (verge) length.'),
  ridge_height_m: z.number().describe('Ridge height above the eave.'),
};

export const RoofOutput = {
  ...measuresShape,
  faces: z.array(
    z.object({
      label: z.string(),
      area_m2: z.number(),
      pitch_deg: z.number(),
    }),
  ),
};

export const DesignOutput = {
  total_area_m2: z.number(),
  gross_area_m2: z.number().describe('What you would get ignoring occlusion.'),
  occluded_area_m2: z.number().describe('The difference, i.e. what would be over-ordered.'),
  buildings: z.array(
    z.object({
      name: z.string(),
      area_m2: z.number(),
      occluded_m2: z.number(),
      ridge_height_m: z.number(),
    }),
  ),
};

export const ListOutput = {
  total: z.number().int().describe('How many projects match the query in total.'),
  count: z.number().int().describe('How many are in this response.'),
  offset: z.number().int(),
  has_more: z.boolean(),
  next_offset: z.number().int().optional(),
  projects: z.array(
    z.object({
      id: z.string(),
      name: z.string(),
      location: z.string().nullable(),
      origin: z.enum(['mine', 'org', 'shared']),
      area_m2: z.number().nullable(),
      updated_at: z.string(),
    }),
  ),
};

export const ProjectOutput = {
  id: z.string(),
  name: z.string(),
  note: z.string(),
  location: z.string().nullable(),
  geometry: z.unknown().describe('Footprint, edge types and pitch.'),
  measures: z.unknown().nullable(),
  updated_at: z.string(),
};

export const SaveOutput = {
  id: z.string(),
  name: z.string(),
  ...measuresShape,
};

export const DormerKindsOutput = {
  kinds: z.array(z.string()),
};
