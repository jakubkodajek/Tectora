// Audit round 25, half B: stepping through the walls over a gable, the wall
// bar's half-hip fields, apply-to-all refused, the app's merge with an
// outside save, the More panel's Delete corner, stacked dialogs, the library
// columns, whole-number fields, the AI settings card, Escape while drawing
// and the Results panel's deducted line. Waits are on the saved file, a
// shown value, a held route or the state of a control; no sleeps.
import type { Page } from "@playwright/test";
import { bar, firstArea, openEditor, selectWall, setField, tool } from "./editor";
import { bridge, createExample, expect, loadProject, test, waitForProject, type App } from "./fixtures";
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

// ---- Apply height and overhang to all (HUNT-2402, owner decision 1).

const core = async (id: string) => await bridge<any>("calc", { project: await loadProject(id) });
async function barArea(page: Page): Promise<number> {
  const text = (await page.locator(".statusbar").textContent()) ?? "";
  const m = text.match(/Plocha střechy:\s*([\d\s,.]+)\s*m²/);
  return m ? Number(m[1].replace(/\s/g, "").replace(",", ".")) : NaN;
}
async function barMatchesCore(page: Page, id: string, what: string) {
  await expect.poll(async () => Math.abs((await barArea(page)) - (await core(id)).totals.roof_area), { message: what, timeout: 10000 }).toBeLessThan(0.01);
}

test("HUNT-2402: apply height and overhang to all is refused, naming the wall whose break would lie below the new eave", async ({ app, page }) => {
  const id = await createExample("hip", "Výška na vše");
  const p = await loadProject(id);
  const eave = p.parts[0].edges[0].eave_height;
  p.parts[0].edges[0].breaks = [{ height: eave + 1, pitch_deg: 20 }];
  p.parts[0].edges[1].eave_height = eave + 2;
  await bridge("save_project", { id, project: p });
  const before = await loadProject(id);
  await openEditor(app, "Výška na vše");
  await firstArea(page);
  await barMatchesCore(page, id, "the job as made");
  const a0 = await barArea(page);
  await selectWall(page, 1);
  const def = bar(page, "def.title");
  await def.getByRole("button", { name: cs("edge.heightAll") }).click();
  const toast = app.toasts().filter({ hasText: cs("edge.heightAllRefused") });
  await expect(toast).toBeVisible();
  await expect(toast).toContainText(`${cs("prob.item.part", { n: 1 })}, ${cs("prob.edge", { n: 1 })}: ${cs("prob.break_below_eave")}`);
  await app.saved();
  expect((await loadProject(id)).parts).toEqual(before.parts);
  expect(await barArea(page)).toBeCloseTo(a0, 2);
  await expect(page.getByTestId("res-not-calculated")).toHaveCount(0);
  // Without the break the same press applies to every wall.
  await selectWall(page, 0);
  await def.getByRole("button", { name: cs("edge.removeBreak") }).click();
  await waitForProject(id, (p) => (p.parts[0].edges[0].breaks ?? []).length === 0);
  await selectWall(page, 1);
  await def.getByRole("button", { name: cs("edge.heightAll") }).click();
  const after = await waitForProject(id, (p) => p.parts[0].edges.every((e: any) => e.eave_height === eave + 2));
  expect(after.parts[0].edges.length).toBe(before.parts[0].edges.length);
  await barMatchesCore(page, id, "applied");
});

// ---- The app's merge with an outside save (ERR-2403, owner decision 5).

/** Holds the editor's checked saves before they reach the bridge, until released. */
async function holdSaves(page: Page) {
  let open!: () => void;
  const gate = new Promise<void>((r) => (open = r));
  let n = 0;
  await page.route("**/save_project_checked", async (route) => {
    n++;
    await gate;
    await route.continue().catch(() => {});
  });
  return { release: open, held: () => n };
}

async function towerJob(app: App, page: Page, mcp: any, name: string) {
  const id = await createExample("gable", name);
  await openEditor(app, name);
  await firstArea(page);
  await mcp.call("transform_part", { id, summary: "copy", op: "move", dx: 16, dy: 0, copies: 1 });
  await mcp.call("set_tower", { id, summary: "tower", center: [6, 4], width: 2, preset: "pyramid", base_height: 5 });
  await waitForProject(id, (p) => (p.towers ?? []).length === 1);
  await expect(page.getByTestId("plan-tower")).toHaveCount(1);
  await bridge("accept_changes", { id }).catch(() => {});
  await barMatchesCore(page, id, "the job as made");
  return id;
}

async function moveBuilding(page: Page, dx: number) {
  await selectWall(page, 0);
  await tool(page, "tool.transform").click();
  const dlg = page.getByRole("dialog", { name: cs("xf.title") });
  await setField(dlg.getByLabel(cs("xf.dx")), dx);
  await dlg.getByRole("button", { name: cs("common.ok") }).click();
  await expect(dlg).toHaveCount(0);
}

async function savedVersionWins(app: App, page: Page, id: string) {
  const toast = app.toasts().filter({ hasText: cs("merge.notMade.title") });
  await expect(toast).toBeVisible();
  await expect(toast).toContainText(cs("tower.over.chimney"));
  await app.saved();
  const p = await loadProject(id);
  expect(p.towers[0].center).toEqual({ x: 6, y: 4 });
  expect(p.chimneys.length).toBe(1);
  expect(p.parts[0].edges[0].start.x).toBe(0);
  // The plan shows the file's job, and a later edit reaches the file.
  await barMatchesCore(page, id, "the saved version");
  await selectWall(page, 4, 1);
  const pitch = bar(page, "def.title").getByLabel(cs("edge.pitch")).first();
  await pitch.fill("30");
  await pitch.press("Enter");
  await waitForProject(id, (p) => p.parts[1].edges[0].pitch_deg === 30);
  await app.saved();
  await barMatchesCore(page, id, "the later edit");
}

test("ERR-2403: a move waiting to be saved that lands its tower on an AI's new chimney is not made: the saved version stays and the user is told", async ({ app, page, mcp }) => {
  const id = await towerJob(app, page, mcp, "R25 merge save");
  const saves = await holdSaves(page);
  await moveBuilding(page, 13);
  await expect.poll(() => saves.held()).toBeGreaterThan(0);
  // The AI puts a chimney where the moved tower will stand; its check sees the tower where it is in the file.
  await mcp.call("set_openings", { id, summary: "Chimney from the drawing.", chimneys: [{ x: 19, y: 4, width: 0.6, depth: 0.6, height: 9 }] });
  await waitForProject(id, (p) => p.chimneys.length === 1);
  saves.release();
  await savedVersionWins(app, page, id);
});

test("ERR-2403: after a failed save, an AI's save that the unsaved move cannot merge with is taken as it is", async ({ app, page, mcp }) => {
  const id = await towerJob(app, page, mcp, "R25 merge reload");
  // The next save fails (a disk error), so the move stays unsaved: "failed".
  let fail = true;
  await page.route("**/save_project_checked", async (route) => {
    if (!fail) return route.continue();
    await route.fulfill({ json: { err: { code: "io", detail: "e2e: disk unavailable" } } });
  });
  await moveBuilding(page, 13);
  await expect(page.locator(".statusbar .save-failed")).toBeVisible();
  // The made-up disk error is logged; nothing else.
  expect(app.errors.every((e) => e.includes("e2e: disk unavailable")), app.errors.join("\n")).toBe(true);
  app.errors.length = 0;
  fail = false;
  await mcp.call("set_openings", { id, summary: "Chimney from the drawing.", chimneys: [{ x: 19, y: 4, width: 0.6, depth: 0.6, height: 9 }] });
  await savedVersionWins(app, page, id);
});

test("ERR-2403: a save the core refuses for a tower over an object offers Undo beside Try again", async ({ app, page }) => {
  const id = await createExample("gable", "R25 undo");
  await openEditor(app, "R25 undo");
  await firstArea(page);
  const p0 = await loadProject(id);
  let refuse = true;
  await page.route("**/save_project_checked", async (route) => {
    if (!refuse) return route.continue();
    await route.fulfill({ json: { err: { code: "out_of_range", detail: "tower_over_object: tower 0 would stand over chimney 0 (0.36 m² of plan)" } } });
  });
  await selectWall(page, 0);
  const pitch = bar(page, "def.title").getByLabel(cs("edge.pitch")).first();
  await pitch.fill("33");
  await pitch.press("Enter");
  const undo = page.getByTestId("save-failed-undo");
  await expect(undo).toBeVisible();
  await expect(undo).toHaveText(cs("editor.undo"));
  expect(app.errors.every((e) => e.includes("tower_over_object")), app.errors.join("\n")).toBe(true);
  app.errors.length = 0;
  refuse = false;
  await undo.click();
  await app.saved();
  expect((await loadProject(id)).parts).toEqual(p0.parts);
});
