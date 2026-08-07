import { auth } from '@/auth';
import { LibraryView } from '@/components/library-view';
import { hasDatabase } from '@/db';
import { parseProjectData, type ProjectResult } from '@tectora/core';
import { DEMO_PROJECTS, type Project } from '@/lib/demo-data';
import { listProjects } from '@/lib/projects';

/* The project library.
 *
 * With no database configured, demo content is shown — so the interface can
 * be reviewed without a backend. With a database, the signed-in user's real
 * projects are loaded.
 */
export default async function LibraryPage() {
  let all: Project[] = DEMO_PROJECTS;

  if (hasDatabase()) {
    const session = await auth();
    if (session?.user?.id && session.user.email) {
      const rows = await listProjects({
        userId: session.user.id,
        email: session.user.email,
      });
      all = rows.map((p) => ({
        id: p.id,
        name: p.name,
        location: p.locationName,
        updatedAt: p.updatedAt.toISOString().slice(0, 10),
        areaM2:
          typeof (p.result as ProjectResult | null)?.roofAreaM2 === 'number'
            ? (p.result as ProjectResult).roofAreaM2
            : null,
        // Every building of the project draws into the card thumbnail.
        footprints: parseProjectData(p.data)
          .buildings.map((b) => b.points as [number, number][])
          .filter((pts) => pts.length >= 3),
        owner: p.scope === 'mine' ? 'me' : p.scope,
      }));
    } else {
      // Nobody is signed in — the library is empty, not demo.
      all = [];
    }
  }

  return <LibraryView all={all} />;
}
