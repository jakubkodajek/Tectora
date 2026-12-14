// Guards for the round-4 audit of 2026-12-14 (d83135a): a settings file
// damaged while the app runs keeps the jobs folder and is said until
// Settings is opened (ERR-401, UX-302); the strip about a chimney that is
// not convex follows the core's verdict (UX-303).
import fs from "node:fs";
import path from "node:path";
import { APP_DIR, CONFIG_DIR } from "./env";
import { bar, clickPlan, firstArea, openEditor, selectWall } from "./editor";
import { createExample, expect, loadProject, test, waitForProject, writeOldJob } from "./fixtures";
import { cs } from "./i18n";
import type { Page } from "@playwright/test";

/** A job in the library from a fixture of the audits, under `name`. */
async function fromFixture(rel: string, name: string): Promise<string> {
  const id = await createExample("gable", name);
  const p = JSON.parse(fs.readFileSync(path.join(APP_DIR, "../tests/fixtures", rel), "utf8"));
  p.name = name;
  writeOldJob(id, p);
  return id;
}

test.describe("round-4 audit (2026-12-14): settings", () => {
  test("ERR-401 / UX-302: a settings file damaged while the app runs keeps the library, stays said, and Settings shows the state", async ({ app, page }) => {
    await createExample("gable", "R4 sedlo");
    await app.open();
    const row = page.getByRole("row").filter({ hasText: "R4 sedlo" });
    await expect(row).toBeVisible();
    const file = path.join(CONFIG_DIR, "settings.json");
    const damaged = '{ "projects_dir": "/srv/zakazky", ';
    fs.writeFileSync(file, damaged);
    // Said once, with its own title and a way to Settings; the jobs stay.
    const toast = app.toasts().filter({ hasText: cs("settings.damaged.title") });
    await expect(toast).toBeVisible();
    await expect(toast).toContainText(cs("err.settings_unreadable"));
    await expect(row).toBeVisible();
    await expect(toast).toHaveCount(1);
    // The notice leads to Settings, which says what is in use.
    await toast.getByRole("button", { name: cs("settings.damaged.open") }).click();
    const dlg = page.getByRole("dialog", { name: cs("settings.title") });
    await expect(dlg).toBeVisible();
    await expect(toast).toHaveCount(0);
    const note = dlg.getByTestId("settings-damaged");
    await expect(note).toContainText(cs("settings.damaged.note"));
    await expect(note).toContainText("settings.json.bad");
    // A change writes a new file and puts the damaged one aside; the note goes.
    await dlg.getByRole("radio", { name: cs("settings.theme.dark") }).click();
    await expect(note).toHaveCount(0);
    expect(fs.readFileSync(path.join(CONFIG_DIR, "settings.json.bad"), "utf8")).toBe(damaged);
    await page.keyboard.press("Escape");
    await expect(row).toBeVisible();
    app.errors.length = 0;
  });
});

test.describe("round-4 audit (2026-12-14): the editor", () => {
  test("UX-303: a joined job the core calculates with a self-crossing chimney says nothing about a roof not calculated", async ({ app, page }) => {
    await fromFixture("audit_r3/chim_bowtie.tectora", "R4 motýlek");
    await openEditor(app, "R4 motýlek");
    await app.saved();
    await expect(page.locator(".warn-bar").filter({ hasText: cs("opening.nonConvexAll", { n: 1 }) })).toHaveCount(0);
  });
});

/** A hip job with roof windows 0.78 × 1.18 m at these corners (x, y). */
async function withWindows(name: string, at: [number, number][]): Promise<string> {
  const id = await createExample("hip", name);
  const p = await loadProject(id);
  p.windows = at.map(([x, y]) => ({ x, y, width: 0.78, height: 1.18 }));
  writeOldJob(id, p);
  return id;
}

/** The start of `opening.tooLarge` in Czech: the reason a too-large window is refused. */
const tooLarge = () => cs("opening.tooLarge", { n: 1, a: "§", f: "§" }).split("§")[0];

/** The toast that says a value left behind was not stored, with `why` in it. */
const notStored = (page: Page, why: string) => page.locator(".stack .toast").filter({ hasText: cs("num.notStored") }).filter({ hasText: why });

// Edge-cases class 1: every way of leaving a field right after typing keeps
// a refused value's reason in sight: OK waits for the check and stays open,
// a step to the next item raises the reason as a notice (UI-401, UI-406).
test.describe("round-4 audit (2026-12-14): a refused value is never dropped without a word", () => {
  test("UI-401: the object dialog's OK waits for the check and stays open with the reason; a second OK closes", async ({ app, page }) => {
    const id = await withWindows("R4 okno dialog", [[3, 1.5]]);
    await openEditor(app, "R4 okno dialog");
    await firstArea(page);
    await clickPlan(page, 3.3, 2);
    await page.getByTestId("object-properties").click();
    const dlg = page.getByTestId("object-dialog");
    await expect(dlg).toBeVisible();
    const width = dlg.getByLabel(cs("opening.width"));
    await width.click();
    await width.press("ControlOrMeta+a");
    await page.keyboard.type("78");
    await page.getByTestId("object-dialog-ok").click();
    await expect(page.getByTestId("num-why")).toContainText(tooLarge());
    await expect(dlg).toBeVisible();
    expect((await loadProject(id)).windows[0].width).toBe(0.78);
    // Seen: the second OK closes with the size kept.
    await page.getByTestId("object-dialog-ok").click();
    await expect(dlg).toHaveCount(0);
    expect((await loadProject(id)).windows[0].width).toBe(0.78);
  });

  for (const how of ["next", "pagedown", "other"] as const) {
    test(`UI-401: a too-large window width left by ${how} raises its reason as a notice`, async ({ app, page }) => {
      const id = await withWindows(`R4 okna ${how}`, [[3, 1.5], [8, 1.5]]);
      await openEditor(app, `R4 okna ${how}`);
      await firstArea(page);
      await clickPlan(page, 3.3, 2);
      const ob = page.getByRole("toolbar", { name: cs("opening.window") });
      const width = ob.getByLabel(cs("opening.width"));
      await width.click();
      await width.press("ControlOrMeta+a");
      await page.keyboard.type("78");
      if (how === "next") await ob.getByRole("button", { name: cs("opening.next") }).click();
      if (how === "pagedown") await width.press("PageDown");
      if (how === "other") await clickPlan(page, 8.3, 2);
      await expect(notStored(page, tooLarge())).toHaveCount(1);
      await expect(app.toasts().filter({ hasText: tooLarge() })).toHaveCount(1);
      expect((await loadProject(id)).windows.map((w: any) => w.width)).toEqual([0.78, 0.78]);
      app.errors.length = 0;
    });
  }

  for (const how of ["next", "pagedown", "other"] as const) {
    test(`UI-406: an overhang out of range left by ${how} raises its reason as a notice`, async ({ app, page }) => {
      const id = await createExample("gable", `R4 přesah ${how}`);
      await openEditor(app, `R4 přesah ${how}`);
      await firstArea(page);
      await selectWall(page, 0);
      const def = bar(page, "def.title");
      const f = def.getByLabel(cs("edge.overhang")).first();
      await f.click();
      await f.press("ControlOrMeta+a");
      await page.keyboard.type("50");
      if (how === "next") await def.getByRole("button", { name: cs("def.next") }).click();
      if (how === "pagedown") await f.press("PageDown");
      if (how === "other") await selectWall(page, 2);
      const range = cs("num.range", { min: "0", max: "20" });
      await expect(notStored(page, range)).toHaveCount(1);
      await expect(notStored(page, cs("def.wall", { n: 1 }))).toHaveCount(1);
      expect((await loadProject(id)).parts[0].edges[0].overhang).toBe(0.5);
      await waitForProject(id, () => true);
    });
  }
});

test.describe("round-4 audit (2026-12-14): new job", () => {
  test("UI-402: a double click on a past job at 1360×860 creates the copy; the list does not move under the pointer", async ({ app, page }) => {
    for (let i = 1; i <= 3; i++) await createExample("gable", `R4 zdroj ${i}`);
    await app.open();
    await page.locator("header").getByRole("button", { name: cs("lib.new") }).click();
    const dlg = page.getByRole("dialog", { name: cs("new.title") });
    await dlg.getByRole("tab", { name: cs("new.past") }).click();
    const opt = dlg.getByRole("option").nth(1);
    const name = ((await opt.locator("strong").textContent()) ?? "").trim();
    const before = (await opt.boundingBox())!;
    await page.mouse.click(before.x + before.width / 2, before.y + before.height / 2);
    await expect(dlg.getByTestId("past-chosen")).toContainText(name);
    expect((await opt.boundingBox())!.y).toBe(before.y);
    await page.keyboard.press("Escape");
    await page.locator("header").getByRole("button", { name: cs("lib.new") }).click();
    await dlg.getByRole("tab", { name: cs("new.past") }).click();
    const again = (await dlg.getByRole("option").nth(1).boundingBox())!;
    await page.mouse.dblclick(again.x + again.width / 2, again.y + again.height / 2);
    await expect(page.locator(".editor input.title")).toHaveValue(cs("lib.copyName", { name }));
  });
});

test.describe("round-4 audit (2026-12-14): the wall bar", () => {
  test("UX-301: a half-hip pitch refused at the eave is no longer marked once the height that fixes it is stored", async ({ app, page }) => {
    const id = await createExample("gable", "R4 polovalba");
    const p = await loadProject(id);
    for (const i of [1, 3]) p.parts[0].edges[i].half_hip = { height: 3, pitch_deg: 50 };
    writeOldJob(id, p);
    await openEditor(app, "R4 polovalba");
    await firstArea(page);
    await selectWall(page, 1);
    const def = bar(page, "def.title");
    const pitch = def.getByLabel(cs("edge.halfHipPitch"));
    await pitch.fill("45");
    await pitch.press("Enter");
    await expect(pitch).toHaveAttribute("aria-invalid", "true");
    const height = def.getByLabel(cs("edge.halfHipHeight"));
    await height.fill("3,5");
    await height.press("Enter");
    await waitForProject(id, (j) => j.parts[0].edges[1].half_hip?.height === 3.5);
    await expect(pitch).not.toHaveAttribute("aria-invalid", "true");
    await expect(page.getByTestId("num-why")).toHaveCount(0);
  });
});

test.describe("round-4 audit (2026-12-14): the wall bar's ranges", () => {
  test("UI-404: overhang and eave height name their own range for any value out of it", async ({ app, page }) => {
    await createExample("gable", "R4 rozsah");
    await openEditor(app, "R4 rozsah");
    await firstArea(page);
    await selectWall(page, 0);
    const def = bar(page, "def.title");
    const why = page.getByTestId("num-why");
    const ov = def.getByLabel(cs("edge.overhang")).first();
    for (const v of ["50", "200000"]) {
      await ov.fill(v);
      await ov.press("Enter");
      await expect(why).toContainText(cs("num.range", { min: "0", max: "20" }));
    }
    if (!(await def.getByLabel(cs("edge.eaveHeight")).isVisible())) await page.getByTestId("def-more").click();
    const eave = def.getByLabel(cs("edge.eaveHeight"));
    await eave.fill("200000");
    await eave.press("Enter");
    await expect(why.filter({ hasText: cs("num.range", { min: "0", max: "1000" }) })).toHaveCount(1);
  });
});
