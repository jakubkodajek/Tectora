// Audit round 25, half B: stepping through the walls over a gable, the wall
// bar's half-hip fields, apply-to-all refused, the app's merge with an
// outside save, the More panel's Delete corner, stacked dialogs, the library
// columns, whole-number fields, the AI settings card, Escape while drawing
// and the Results panel's deducted line. Waits are on the saved file, a
// shown value, a held route or the state of a control; no sleeps.
import { bar, openEditor, selectWall } from "./editor";
import { createExample, expect, loadProject, test, waitForProject } from "./fixtures";
import { cs } from "./i18n";

// TECTORA_SHOTS=<folder>/ saves a screenshot after each test (fix evidence).
test.afterEach(async ({ page }, info) => {
  const dir = process.env.TECTORA_SHOTS;
  if (!dir) return;
  const id = info.title.match(/(HUNT|UX|UI|ERR)-\d+/)?.[0] ?? "r25";
  const n = info.title.replace(/[^a-z0-9]+/gi, "-").slice(0, 40);
  await page.screenshot({ path: `${dir}r25-${id}-${n}-${process.env.TECTORA_SHOTS_TAG ?? "after"}.png`, timeout: 10_000 }).catch(() => {});
});

// ---- Stepping through the walls (UX-2401).

test.describe("stepping through the walls over a gable", () => {
  for (const key of ["Shift+Enter", "PageDown"]) {
    test(`UX-2401: pitch, ${key} over a gable, ${key}, pitch types the pitch into the eave wall, not the building height`, async ({ app, page }) => {
      const id = await createExample("gable", "Kroky");
      const before = await loadProject(id);
      const eaves = before.parts[0].edges.map((e: any) => e.eave_height);
      expect(before.parts[0].edges.map((e: any) => e.pitch_deg === 90)).toEqual([false, true, false, true]);
      await openEditor(app, "Kroky");
      const def = bar(page, "def.title");
      const which = def.locator(".which strong");
      await selectWall(page, 0);
      const pitch = def.getByLabel(cs("edge.pitch")).first();
      await pitch.fill("31");
      await page.keyboard.press(key);
      await expect(which).toHaveText(cs("def.wall", { n: 2 }));
      // A gable: the pitch is disabled, the focus stands in another field.
      await expect(pitch).toBeDisabled();
      await expect(def.getByTestId("building-height")).toBeFocused();
      await page.keyboard.press(key);
      await expect(which).toHaveText(cs("def.wall", { n: 3 }));
      // The eave wall again: the pitch has the focus back.
      await expect(pitch).toBeFocused();
      await page.keyboard.type("33");
      await page.keyboard.press(key);
      await expect(which).toHaveText(cs("def.wall", { n: 4 }));
      const p = await waitForProject(id, (p) => p.parts[0].edges[2].pitch_deg === 33);
      expect(p.parts[0].edges.map((e: any) => e.pitch_deg)).toEqual([31, 90, 33, 90]);
      expect(p.parts[0].edges.map((e: any) => e.eave_height)).toEqual(eaves);
    });
  }

  test("UX-2401: typing in the stand-in field makes it the field the next step keeps", async ({ app, page }) => {
    const id = await createExample("gable", "Kroky 2");
    await openEditor(app, "Kroky 2");
    const def = bar(page, "def.title");
    const which = def.locator(".which strong");
    await selectWall(page, 0);
    await def.getByLabel(cs("edge.pitch")).first().fill("31");
    await page.keyboard.press("Shift+Enter");
    await expect(which).toHaveText(cs("def.wall", { n: 2 }));
    const height = def.getByTestId("building-height");
    await expect(height).toBeFocused();
    await page.keyboard.press("Control+A");
    await page.keyboard.type("4");
    await page.keyboard.press("Shift+Enter");
    await expect(which).toHaveText(cs("def.wall", { n: 3 }));
    await expect(height).toBeFocused();
    await waitForProject(id, (p) => p.parts[0].edges[0].pitch_deg === 31 && p.parts[0].edges[2].eave_height === 4);
  });
});

// ---- The half-hip on the wall bar (UX-2402, UX-2403, UX-2404).

test.describe("half-hip fields", () => {
  async function halfHipWall(app: import("./fixtures").App, name: string) {
    const id = await createExample("gable", name);
    await openEditor(app, name);
    const page = app.page;
    await selectWall(page, 1);
    const def = bar(page, "def.title");
    await def.getByRole("checkbox", { name: cs("edge.halfHip") }).check();
    const p = await waitForProject(id, (p) => !!p.parts[0].edges[1].half_hip);
    return { id, def, hh: p.parts[0].edges[1].half_hip, eave: p.parts[0].edges[1].eave_height };
  }

  test("UX-2402: a gable with a half-hip shows its material, which the half-hip's face is counted in", async ({ app, page }) => {
    const { id, def } = await halfHipWall(app, "Materiál polovalby");
    const material = def.getByRole("combobox", { name: cs("edge.material") });
    await expect(material).toBeVisible();
    await material.selectOption({ index: 1 });
    await waitForProject(id, (p) => (p.parts[0].edges[1].material ?? 1) !== 1);
    await expect(page.getByTestId("def-more-count")).toBeVisible();
    await expect(def.getByTestId("def-more")).toHaveAttribute("title", new RegExp(cs("edge.material")));
    await expect(def.getByRole("button", { name: cs("edge.materialAll") })).toBeVisible();
  });

  test("UX-2403: Add break on a half-hip gable proposes a break above the half-hip at a lower pitch", async ({ app }) => {
    const { id, def, hh } = await halfHipWall(app, "Zlom nad polovalbou");
    await def.getByRole("button", { name: cs("edge.addBreak") }).click();
    const p = await waitForProject(id, (p) => (p.parts[0].edges[1].breaks ?? []).length === 1);
    const b = p.parts[0].edges[1].breaks[0];
    expect(b.height).toBeGreaterThan(hh.height);
    expect(b.pitch_deg).toBeLessThan(hh.pitch_deg);
    // The roof is still the standard calculation.
    await expect(app.page.getByText(cs("res.warn.not_calculated_by_core").slice(0, 30))).toHaveCount(0);
  });

  test("UX-2404: a half-hip height below the eave is refused on the field and the roof keeps its area", async ({ app, page }) => {
    const { id, def, hh, eave } = await halfHipWall(app, "Polovalba pod okapem");
    const field = def.getByLabel(cs("edge.halfHipHeight"));
    await expect(field).toHaveValue(/\d/);
    await field.fill("1,5");
    await field.press("Tab");
    await expect(field).toHaveAttribute("aria-invalid", "true");
    expect(1.5).toBeLessThan(eave);
    // Nothing reached the file.
    const p = await loadProject(id);
    expect(p.parts[0].edges[1].half_hip.height).toBe(hh.height);
    await expect(page.getByTestId("res-not-calculated")).toHaveCount(0);
    // The hint says the height is above ground.
    await expect(def.locator("span", { hasText: cs("edge.halfHipHeight") })).toHaveAttribute("title", cs("edge.halfHipHeightHint"));
  });
});
