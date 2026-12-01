// ERR-001 / TEST-001 (review 2026-11-28): Undo and Redo put an object back
// where the job had it, also where that is off the roof (a job saved before
// the on-roof rule). The restore is saved, and so is every later edit.
// Edge cases class 23.
import { bar, clickPlan, openEditor, selectWall, setField } from "../support/editor";
import { bridge, createExample, expect, loadProject, test, waitForProject, writeOldJob } from "../support/fixtures";
import { cs } from "../support/i18n";

const sq = (x: number, y: number) => ({ corners: [{ x, y }, { x: x + 0.6, y }, { x: x + 0.6, y: y + 0.6 }, { x, y: y + 0.6 }], height: 6.5 });
const kinds = [
  { key: "chimney", list: "chimneys", bar: "opening.chimney" },
  { key: "hole", list: "roof_openings", bar: "opening.hole" },
] as const;
const xOf = (p: any, list: string) => p[list][0].corners[0].x;
const offToast = (app: { toasts(): import("@playwright/test").Locator }) => app.toasts().filter({ hasText: cs("opening.offRoof.title") });

test.describe("Undo across an object that stood off the roof", () => {
  for (const k of kinds) {
    test(`${k.key}: moved onto the roof, Undo, a later edit, Redo all save`, async ({ app, page }) => {
      const id = await createExample("gable", `Undo mimo ${k.key}`);
      const p = await loadProject(id);
      // The gable's roof ends at x = 12.5: this one reaches 12.8.
      p[k.list] = [sq(12.2, 5.5)];
      writeOldJob(id, p);
      await openEditor(app, `Undo mimo ${k.key}`);
      await clickPlan(page, 12.3, 5.8);
      const ob = bar(page, k.bar);
      await ob.getByTestId("object-more").click();
      await setField(ob.getByLabel(cs("place.cornerX")), "10");
      await waitForProject(id, (p) => xOf(p, k.list) === 10);
      await page.locator("body").press("ControlOrMeta+z");
      await waitForProject(id, (p) => xOf(p, k.list) === 12.2);
      await app.saved();
      await expect(offToast(app)).toHaveCount(0);
      // Edits after the Undo are written too.
      await selectWall(page, 0);
      await setField(bar(page, "def.title").getByLabel(cs("edge.pitch")), 35);
      await waitForProject(id, (p) => p.parts[0].edges[0].pitch_deg === 35);
      await app.saved();
      expect(xOf(await loadProject(id), k.list)).toBe(12.2);
      // Redo of the move onto the roof saves as well.
      await page.locator("body").press("ControlOrMeta+Shift+z");
      await app.saved();
      await expect(offToast(app)).toHaveCount(0);
    });
  }

  test("window: Undo puts it back off the roof and saves", async ({ app, page }) => {
    const id = await createExample("gable", "Undo mimo okno");
    const p = await loadProject(id);
    p.windows = [{ x: 12.2, y: 1.5, width: 0.78, height: 1.18 }];
    writeOldJob(id, p);
    await openEditor(app, "Undo mimo okno");
    await clickPlan(page, 12.4, 2.2);
    const ob = bar(page, "opening.window");
    await ob.getByTestId("object-more").click();
    await setField(ob.getByLabel(cs("place.cornerX")), "10");
    await waitForProject(id, (p) => p.windows[0].x === 10);
    await page.locator("body").press("ControlOrMeta+z");
    await waitForProject(id, (p) => p.windows[0].x === 12.2);
    await app.saved();
    await expect(offToast(app)).toHaveCount(0);
  });
});
