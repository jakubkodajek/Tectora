// The roof check in the Results tab (plan target/work/roof-check/plan.md,
// AC 11): the AI records evidence over MCP, the user presses the check
// button, the answer of the app's `roof_check` command shows the count line,
// a warning row for a mismatching reading and the drawing rows as "cannot be
// checked" (the app reads no drawing); editing a wall marks the check stale.
// Every wait is a gate on what the page shows, never a fixed hold.
import type { Page } from "@playwright/test";
import { selectWall, setField, bar } from "./editor";
import { createExample, expect, loadProject, test, waitForProject } from "./fixtures";
import { cs } from "./i18n";

const dockTab = (page: Page, key: string) => page.locator("aside .tabs").getByRole("tab", { name: cs(key) });
const section = (page: Page) => page.locator(".results").getByRole("region", { name: cs("chk.title") });

test.describe("roof check", () => {
  test("pressing the check button shows the answer; an edit marks it stale", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "Kontrola");
    const eave = (await loadProject(id)).parts[0].edges[0].eave_height as number;
    await mcp.call("set_evidence", {
      id,
      summary: "Hodnoty z půdorysu střechy",
      sheets: [{ file: "pudorys.pdf", page: 0, role: "roof_plan", title: "Půdorys střechy", scale: 100, origin_sheet_mm: [50, 200] }],
      readings: [
        // Matches the job.
        { kind: "pitch", value: 40, part: 0, wall: 0, sheet: 0 },
        // Half a metre off: a warning row.
        { kind: "eave_height", value: eave + 0.5, text: "+3,500", part: 0, wall: 0, sheet: 0 },
      ],
    });
    // The evidence was saved before the app opened: without follow mode off
    // the app would follow that AI save straight into the editor.
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola");
    // The AI's save opens a review; the check does not depend on it.
    await dockTab(page, "dock.results").click();
    const box = section(page);
    await expect(box).toBeVisible();
    await box.getByRole("button", { name: cs("chk.run") }).click();

    // Gate: the answer is in when the count line shows.
    const counts = box.locator(".counts");
    await expect(counts).toBeVisible();
    await expect(counts).toContainText(/\d/);
    // The mismatching eave height is a warning row with the drawing's value.
    const warn = box.locator("[data-status='warning']", { hasText: cs("chk.what.eave_height") });
    await expect(warn).toHaveCount(1);
    await expect(warn).toContainText((eave + 0.5).toFixed(2).replace(".", ","));
    // The drawing rows cannot be checked in the app, and say why.
    const drawing = box.locator("[data-group='drawing'] [data-status='cannot_check']");
    await expect(drawing.first()).toBeVisible();
    await expect(drawing.first()).toContainText(cs("chk.reason.drawing_not_read_here"));
    await expect(box).not.toContainText(cs("chk.stale"));

    // Editing a wall: the check is stale until it is run again.
    await selectWall(page, 0);
    await setField(bar(page, "def.title").getByLabel(cs("edge.pitch")), 35);
    await waitForProject(id, (p) => p.parts[0].edges[0].pitch_deg === 35);
    await dockTab(page, "dock.results").click();
    await expect(section(page)).toContainText(cs("chk.stale"));
    await section(page).getByRole("button", { name: cs("chk.run") }).click();
    await expect(section(page)).not.toContainText(cs("chk.stale"));
    // The pitch reading of 40° now differs from the wall's 35°.
    await expect(section(page).locator("[data-status='warning']", { hasText: cs("chk.what.pitch", { n: 1 }) })).toHaveCount(1);
  });
});
