// The roof check in the Results tab (plan target/work/roof-check/plan.md,
// AC 11): the AI records evidence over MCP, the user presses the check
// button, the answer of the app's `roof_check` command shows the count line,
// a warning row for a mismatching reading and the drawing rows as "cannot be
// checked" (the app reads no drawing); editing a wall marks the check stale.
// Every wait is a gate on what the page shows, never a fixed hold.
import type { Page } from "@playwright/test";
import { selectWall, setField, bar } from "./editor";
import { bridge, createExample, expect, loadProject, scratchFile, test, waitForProject } from "./fixtures";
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

// ================================================== fix round 1 (roof-check)
// Regression tests of UI-001 and UI-002 (target/work/roof-check/fix-r1.md).

/** A gable job whose wall 1 has a mismatching eave reading (a row that points at the wall) and a chimney. */
async function jobWithWallRow(mcp: any, name: string): Promise<string> {
  const id = await createExample("gable", name);
  const eave = (await loadProject(id)).parts[0].edges[0].eave_height as number;
  await mcp.call("set_evidence", {
    id,
    summary: "Hodnoty z půdorysu střechy",
    sheets: [],
    readings: [{ kind: "eave_height", value: eave + 0.5, part: 0, wall: 0 }],
  });
  await mcp.call("add_object", { id, summary: "Komín", kind: "chimney", x: 3, y: 2, width: 0.6, depth: 0.6 });
  await bridge("accept_changes", { id }).catch(() => {});
  return id;
}

test.describe("roof check, fix round 1", () => {
  test("UI-001: pressing a wall row while a chimney is selected shows the wall's definition bar", async ({ app, page, mcp }) => {
    await jobWithWallRow(mcp, "Kontrola řádek");
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola řádek");
    await dockTab(page, "dock.results").click();
    const box = section(page);
    await box.getByRole("button", { name: cs("chk.run") }).click();
    const row = box.locator("[data-status='warning']", { hasText: cs("chk.what.eave_height") });
    await expect(row).toHaveCount(1);
    // Control: with nothing else selected the press shows the wall's bar.
    await row.getByRole("button").click();
    await expect(bar(page, "def.title")).toBeVisible();
    // Select the chimney in the plan: its bar replaces the wall's.
    const chimney = page.locator("path.opening.chimney").first();
    await expect(chimney).toBeVisible();
    const bb = (await chimney.boundingBox())!;
    await page.mouse.click(bb.x + bb.width / 2, bb.y + bb.height / 2);
    await expect(bar(page, "opening.chimney")).toBeVisible();
    // Press the wall row again.
    await row.getByRole("button").click();
    // The wall is selected behind its own bar, the chimney's bar is gone.
    await expect(bar(page, "def.title")).toBeVisible();
    await expect(bar(page, "opening.chimney")).toHaveCount(0);
    expect(app.errors).toEqual([]);
  });

  test("UI-002: running the check from the keyboard keeps the focus on the section", async ({ app, page, mcp }) => {
    await jobWithWallRow(mcp, "Kontrola klávesnice");
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola klávesnice");
    await dockTab(page, "dock.results").click();
    const box = section(page);
    const run = box.getByRole("button", { name: cs("chk.run") });
    await run.focus();
    await page.keyboard.press("Enter");
    // Gate: the answer is in.
    await expect(box.locator(".counts")).toBeVisible();
    await expect(box.getByRole("button", { name: cs("chk.run") })).toBeVisible();
    const inside = await box.evaluate((el) => el.contains(document.activeElement) && document.activeElement !== document.body);
    const active = await page.evaluate(() => document.activeElement?.tagName ?? "none");
    expect(inside, `focus after Enter: ${active}`).toBe(true);
  });
});

// ======================================== release-0.13.0 review, round 3
// ERR-001: the attachments are an input of the check; the stale mark stays
// while a new check runs.

test.describe("roof check, fix round 3", () => {
  test("ERR-001: attaching or removing the drawing marks the check stale, also while it runs again", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "Kontrola soubory");
    await mcp.call("set_evidence", {
      id,
      summary: "Hodnoty z půdorysu střechy",
      sheets: [{ file: "pudorys.pdf", page: 0, role: "roof_plan", title: "Půdorys střechy", scale: 100, origin_sheet_mm: [50, 200] }],
      readings: [{ kind: "pitch", value: 40, part: 0, wall: 0, sheet: 0 }],
    });
    await bridge("accept_changes", { id }).catch(() => {});
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola soubory");
    await dockTab(page, "dock.results").click();
    const box = section(page);
    await box.getByRole("button", { name: cs("chk.run") }).click();
    const missing = box.locator("[data-code='sheet_not_attached']");
    await expect(missing).toHaveCount(1);
    await expect(box).not.toContainText(cs("chk.stale"));

    // Attached outside the editor (as the AI or another window would).
    await bridge("attach_files", { id, paths: [scratchFile("pudorys.pdf", "%PDF-1.4\n")] });
    await expect(box).toContainText(cs("chk.stale"));

    // Run again with the answer held: the old answer keeps its stale mark.
    let release!: () => void;
    const held = new Promise<void>((r) => (release = r));
    let asked!: () => void;
    const arrived = new Promise<void>((r) => (asked = r));
    await page.route("**/roof_check", async (route) => {
      asked();
      await held;
      await route.continue();
    });
    await box.getByRole("button", { name: cs("chk.run") }).click();
    await arrived;
    await expect(box.getByRole("button", { name: cs("chk.running") })).toBeVisible();
    await expect(box).toContainText(cs("chk.stale"));
    release();
    await expect(box.getByRole("button", { name: cs("chk.run") })).toBeVisible();
    await expect(box).not.toContainText(cs("chk.stale"));
    await expect(missing).toHaveCount(0);
    await page.unroute("**/roof_check");

    // Removed again: stale.
    await bridge("remove_attachment", { id, name: "pudorys.pdf" });
    await expect(box).toContainText(cs("chk.stale"));
    expect(app.errors).toEqual([]);
  });
});
