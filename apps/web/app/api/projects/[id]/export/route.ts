/* Downloading the take-off.
 *
 * Generated on the server rather than in the browser: an MCP tool needs a link
 * it can hand over, and a spreadsheet library is a lot of JavaScript to ship to
 * a phone on a building site.
 *
 * The numbers are recomputed here from the stored geometry — the cached result
 * is for the listing, and a file that says something different from what the
 * editor shows would be worse than no file.
 */

import type { NextRequest } from 'next/server';
import { calculateDesign, measureRoof, parseProjectData } from '@tectora/core';
import { auth } from '@/auth';
import { hasDatabase } from '@/db';
import { explainEngineError } from '@/lib/engine-errors';
import { cs } from '@/lib/i18n/cs';
import { getProject } from '@/lib/projects';
import {
  buildCsv,
  buildProjectFile,
  buildWorkbook,
  type ExportBuilding,
} from '@/lib/export-xlsx';
import { buildSvg, type DrawingBuilding } from '@/lib/export-drawing';
import { buildPdf } from '@/lib/export-pdf';

const safeName = (s: string) =>
  (s.trim() || 'zakazka')
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/[^a-zA-Z0-9 _-]/g, '')
    .trim()
    .replace(/\s+/g, '-')
    .slice(0, 60) || 'zakazka';

export async function GET(
  req: NextRequest,
  { params }: { params: Promise<{ id: string }> },
) {
  if (!hasDatabase()) return new Response('export unavailable', { status: 503 });

  const session = await auth();
  if (!session?.user?.id || !session.user.email) {
    return new Response('unauthorized', { status: 401 });
  }

  const { id } = await params;
  const format = new URL(req.url).searchParams.get('format') ?? 'xlsx';

  let project;
  try {
    project = await getProject(
      { userId: session.user.id, email: session.user.email },
      id,
    );
  } catch {
    return new Response('not found', { status: 404 });
  }

  const data = parseProjectData(project.data);
  const name = safeName(project.name);

  if (format === 'tectora') {
    return new Response(buildProjectFile(project.name, data.buildings), {
      headers: {
        'content-type': 'application/json; charset=utf-8',
        'content-disposition': `attachment; filename="${name}.tectora"`,
      },
    });
  }

  // The drawing needs the geometry, not only the totals, so it is collected
  // on the same pass — measuring twice would risk the two disagreeing.
  const drawing: DrawingBuilding[] = [];

  const rows: ExportBuilding[] = data.buildings.map((b, i) => {
    const label = b.name?.trim() || `Budova ${i + 1}`;
    if (b.points.length < 3) {
      return blank(label, 'Nedokončený půdorys');
    }
    try {
      const perEdge = b.edgePitches?.some((p) => p != null)
        ? b.points.map((_, j) => ({ pitchDeg: b.edgePitches?.[j] ?? b.pitchDeg }))
        : undefined;
      const m = measureRoof(b.points, b.pitchDeg, b.edgeTypes, [], perEdge, b.dormers ?? []);
      drawing.push({ name: label, measures: m, footprint: b.points });
      return {
        name: label,
        roofAreaM2: m.totalAreaM2,
        planAreaM2: m.planAreaM2,
        ridgeM: m.ridgeLengthM,
        hipCount: m.hipCount,
        hipM: m.hipLengthM,
        valleyCount: m.valleyCount,
        valleyM: m.valleyLengthM,
        eavesM: m.eavesPerimeterM,
        rakeM: m.rakeLengthM,
        apexHeightM: m.apexHeightM + b.eaveHeightM,
      };
    } catch (e) {
      // A downloaded file has no interface around it to ask, so it speaks the
      // default language.
      return blank(label, cs.errors[explainEngineError(e).kind]);
    }
  });

  // Occlusion is a property of the design, not of any one building.
  let occludedM2 = 0;
  try {
    const usable = data.buildings.filter((b, i) => b.points.length >= 3 && !rows[i].failedReason);
    if (usable.length > 1) {
      occludedM2 = calculateDesign(
        usable.map((b, i) => ({
          name: b.name ?? `Budova ${i + 1}`,
          footprint: b.points,
          pitchDeg: b.pitchDeg,
          eaveHeightM: b.eaveHeightM,
        })),
      ).occludedAreaM2;
    }
  } catch {
    occludedM2 = 0;
  }

  const input = {
    projectName: project.name,
    location: project.locationName,
    note: project.note,
    buildings: rows,
    occludedM2,
  };

  if (format === 'svg') {
    return new Response(buildSvg(drawing, project.name), {
      headers: {
        'content-type': 'image/svg+xml; charset=utf-8',
        'content-disposition': `attachment; filename="${name}.svg"`,
      },
    });
  }

  if (format === 'pdf') {
    const pdf = await buildPdf(input, drawing);
    return new Response(pdf.buffer as ArrayBuffer, {
      headers: {
        'content-type': 'application/pdf',
        'content-disposition': `attachment; filename="${name}.pdf"`,
      },
    });
  }

  if (format === 'csv') {
    return new Response(buildCsv(input), {
      headers: {
        'content-type': 'text/csv; charset=utf-8',
        'content-disposition': `attachment; filename="${name}.csv"`,
      },
    });
  }

  const xlsx = await buildWorkbook(input);
  return new Response(xlsx, {
    headers: {
      'content-type':
        'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
      'content-disposition': `attachment; filename="${name}.xlsx"`,
    },
  });
}

const blank = (name: string, failedReason: string): ExportBuilding => ({
  name,
  roofAreaM2: 0,
  planAreaM2: 0,
  ridgeM: 0,
  hipCount: 0,
  hipM: 0,
  valleyCount: 0,
  valleyM: 0,
  eavesM: 0,
  rakeM: 0,
  apexHeightM: 0,
  failedReason,
});
