// Audit round 25, half B: stepping through the walls over a gable, the wall
// bar's half-hip fields, apply-to-all refused, the app's merge with an
// outside save, the More panel's Delete corner, stacked dialogs, the library
// columns, whole-number fields, the AI settings card, Escape while drawing
// and the Results panel's deducted line. Waits are on the saved file, a
// shown value, a held route or the state of a control; no sleeps.
import fs from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { E2E_DIR } from "../support/env";
import { hold } from "../support/review";
import { bar, clickPlan, firstArea, openEditor, selectWall, setField, tool } from "../support/editor";
import { bridge, createExample, expect, listProjects, loadProject, test, waitForProject, writeOldJob, type App, type Locale } from "../support/fixtures";
import { cs, tr } from "../support/i18n";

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
  async function halfHipWall(app: import("../support/fixtures").App, name: string) {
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
  await expect(toast).toContainText(`${cs("prob.item.part", { n: 1 })}, ${cs("prob.edge", { n: 1 })}: ${cs("wall.rule.break_below_eave")}`);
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

// ---- Delete corner beside the More panel's rows (UI-2401).

for (const locale of ["cs", "de"] as const) {
  for (const n of [2, 3]) {
    test(`UI-2401: with ${n} breaks at 1360x860 ${locale}, Add break and every break field are clear of Delete corner`, async ({ app, page }) => {
      // Every control of the row is scrolled to and hit-tested: slow on a loaded runner.
      test.slow();
      await page.setViewportSize({ width: 1360, height: 860 });
      const id = await createExample("hip", "Zlomy");
      const p = await loadProject(id);
      const e = p.parts[0].edges[0].eave_height;
      p.parts[0].edges[0].breaks = Array.from({ length: n }, (_, i) => ({ height: e + 1 + i, pitch_deg: 35 - 8 * i }));
      await bridge("save_project", { id, project: p });
      await app.open({ locale, prefs: { wallMore: true } });
      await app.openJob("Zlomy");
      const def = page.getByRole("toolbar", { name: tr(locale, "def.title") });
      await page.locator(".view .wrap > svg g.edge line.hit").nth(0).dispatchEvent("pointerdown", { button: 0 });
      await expect(def.locator(".which strong")).toHaveText(tr(locale, "def.wall", { n: 1 }));
      const del = def.getByRole("button", { name: tr(locale, "edge.deleteVertex"), exact: true });
      await expect(del).toBeVisible();
      const d = (await del.boundingBox())!;
      const scroll = page.getByTestId("def-more-scroll");
      // Each control of the first row, scrolled into view, is what a press on it hits.
      const controls = def.locator("#def-grp-roof ~ .fields").locator("input, button");
      const count = await controls.count();
      expect(count).toBeGreaterThan(2 * n);
      for (let i = 0; i < count; i++) {
        const c = controls.nth(i);
        await c.scrollIntoViewIfNeeded();
        const b = (await c.boundingBox())!;
        const s = (await scroll.boundingBox())!;
        expect(b.x + b.width, `control ${i} inside the scrolled area`).toBeLessThanOrEqual(s.x + s.width + 1);
        expect(b.x + b.width <= d.x || b.x >= d.x + d.width || b.y + b.height <= d.y || b.y >= d.y + d.height, `control ${i} clear of Delete`).toBe(true);
        const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest("input, button") === null ? "none" : "ok", [b.x + b.width / 2, b.y + b.height / 2]);
        expect(hit).toBe("ok");
      }
      const add = def.getByRole("button", { name: tr(locale, "edge.addBreak"), exact: true });
      await add.scrollIntoViewIfNeeded();
      const a = (await add.boundingBox())!;
      const hitAdd = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest("button")?.textContent?.trim() ?? "", [a.x + a.width / 2, a.y + a.height / 2]);
      expect(hitAdd).toContain(tr(locale, "edge.addBreak"));
      // Delete is still where it was, and the rows of an eave wall without breaks fit.
      expect((await del.boundingBox())!.x).toBeCloseTo(d.x, 0);
      expect(app.errors).toEqual([]);
    });
  }
}

test("UI-2401: Tab through the More strip at 960x540 never focuses a field under Delete corner", async ({ app, page }) => {
  await page.setViewportSize({ width: 960, height: 540 });
  const id = await createExample("hip", "Pás");
  const p = await loadProject(id);
  const e = p.parts[0].edges[0].eave_height;
  p.parts[0].edges[0].breaks = [1, 2, 3].map((i) => ({ height: e + i, pitch_deg: 35 - 8 * i }));
  await bridge("save_project", { id, project: p });
  await app.open({ prefs: { wallMore: true } });
  await app.openJob("Pás");
  await selectWall(page, 0);
  const def = bar(page, "def.title");
  const del = def.getByRole("button", { name: cs("edge.deleteVertex"), exact: true });
  await expect(del).toBeVisible();
  const d = (await del.boundingBox())!;
  await def.getByLabel(cs("edge.breakHeight", { n: 1 })).focus();
  for (let i = 0; i < 12; i++) {
    const box = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement | null;
      if (!el || !el.closest("#def-more-row") || el.closest("[data-testid=def-delete-corner]")) return null;
      const r = el.getBoundingClientRect();
      return { x: r.x, w: r.width, name: el.getAttribute("aria-label") ?? el.textContent ?? "" };
    });
    if (box) expect(box.x + box.w <= d.x + 0.5 || box.x >= d.x + d.width - 0.5, `${box.name} clear of Delete`).toBe(true);
    await page.keyboard.press("Tab");
  }
  expect(app.errors).toEqual([]);
});

// ---- A dialog the AI opens over the user's dialog (UI-2402).

test("UI-2402: an AI's folder request over New job takes the focus and the keys; one Escape closes only the request", async ({ app, page, mcp }) => {
  await app.open();
  await page.locator("header").getByRole("button", { name: cs("lib.new") }).click();
  const newJob = page.getByRole("dialog", { name: cs("new.title") });
  const name = newJob.getByLabel(cs("job.name"));
  await name.fill("Moje zakázka");
  const other = path.join(E2E_DIR, "r25-folder");
  fs.rmSync(other, { recursive: true, force: true });
  fs.mkdirSync(other, { recursive: true });
  await mcp.call("update_settings", { projects_dir: other, summary: "Use the shared folder" });
  const request = page.getByRole("dialog", { name: cs("folderReq.title") });
  await expect(request).toBeVisible();
  // The request has the focus: typing does not reach the covered name.
  await expect.poll(() => page.evaluate(() => document.activeElement?.closest('[role="dialog"]')?.getAttribute("aria-label"))).toBe(cs("folderReq.title"));
  await page.keyboard.type("XYZ");
  await expect(name).toHaveValue("Moje zakázka");
  // Tab reaches Keep and Allow and stays in the request.
  const seen = new Set<string>();
  for (let i = 0; i < 6; i++) {
    await page.keyboard.press("Tab");
    const at = await page.evaluate(() => ({ text: document.activeElement?.textContent?.trim() ?? "", dlg: document.activeElement?.closest('[role="dialog"]')?.getAttribute("aria-label") ?? "" }));
    expect(at.dlg).toBe(cs("folderReq.title"));
    seen.add(at.text);
  }
  expect(seen).toContain(cs("folderReq.keep"));
  expect(seen).toContain(cs("folderReq.allow"));
  // One Escape: the request is refused, New job stays with the typed name.
  await page.keyboard.press("Escape");
  await expect(request).toHaveCount(0);
  await expect(newJob).toBeVisible();
  await expect(name).toHaveValue("Moje zakázka");
  // The focus goes back into New job, and Escape now closes it.
  await expect.poll(() => page.evaluate(() => document.activeElement?.closest('[role="dialog"]')?.getAttribute("aria-label") ?? "")).toBe(cs("new.title"));
  await page.keyboard.press("Escape");
  await expect(newJob).toHaveCount(0);
  expect((await mcp.call("get_settings")).effective.projects_dir).not.toBe(other);
});

// ---- Long job texts with the job card open (UI-2403).

for (const [locale, w, h] of [["cs", 1360, 860], ["de", 960, 540]] as const) {
  test(`UI-2403: with a row selected at ${w}x${h} ${locale}, one job's long number, customer and name keep every column in the list`, async ({ app, page }) => {
    await page.setViewportSize({ width: w, height: h });
    const id = await createExample("gable", "Dlouhé " + "jméno ".repeat(44).trim());
    await createExample("hip", "Krátká");
    const p = await loadProject(id);
    p.job.number = "2026-" + "0".repeat(397);
    p.job.customer = "Zákazník ".repeat(33).trim();
    p.job.address = "Ulice ".repeat(55).trim();
    writeOldJob(id, p);
    await app.open({ locale: locale as Locale });
    const table = page.locator("table");
    const row = table.locator("tbody tr", { hasText: "Krátká" });
    await row.click();
    const long = table.locator("tbody tr", { hasText: "Dlouhé" });
    await long.click();
    await expect(long).toHaveClass(/\bsel\b/);
    const fit = await page.evaluate(() => {
      const t = document.querySelector("table")!;
      let el: HTMLElement | null = t.parentElement;
      while (el && getComputedStyle(el).overflowX !== "auto" && getComputedStyle(el).overflowX !== "scroll") el = el.parentElement;
      const scroller = el ?? document.scrollingElement!;
      return { sw: scroller.scrollWidth, cw: scroller.clientWidth, right: scroller.getBoundingClientRect().right };
    });
    expect(fit.sw, JSON.stringify(fit)).toBeLessThanOrEqual(fit.cw + 1);
    for (const r of [row, long]) {
      for (const col of ["num", "c-mod", "c-status"]) {
        const b = (await r.locator(`td.${col}`).boundingBox())!;
        expect(b.x + b.width, `${col} inside the list`).toBeLessThanOrEqual(fit.right + 1);
      }
    }
    // The card's name is clamped and whole in its title.
    const h3 = page.locator(".detail h3");
    await expect(h3).toHaveAttribute("title", p.name);
    const hb = (await h3.boundingBox())!;
    expect(hb.height).toBeLessThan(5 * 24);
  });
}

// ---- Whole-number fields (UI-2406).

test("UI-2406: 5,5 polygon sides are refused on the field as not a whole number, with no error toast", async ({ app, page }) => {
  await createExample("hip", "Strany");
  await openEditor(app, "Strany");
  await firstArea(page);
  await tool(page, "tool.standard").click();
  const dlg = page.getByRole("dialog", { name: cs("std.title") });
  await dlg.getByRole("radio", { name: cs("std.polygon") }).click();
  const sides = dlg.getByLabel(cs("std.sides"));
  await sides.fill("5,5");
  await sides.press("Tab");
  await expect(sides).toHaveAttribute("aria-invalid", "true");
  await expect(sides).toHaveAttribute("title", cs("num.whole"));
  await expect(app.toasts()).toHaveCount(0);
  await expect(dlg).not.toContainText(cs("err.unknown"));
  // A whole number is taken.
  await sides.fill("6");
  await sides.press("Tab");
  await expect(sides).not.toHaveAttribute("aria-invalid", "true");
});

// ---- Escape while drawing takes the typing back (HUNT-2408).

for (const field of ["length", "angle"] as const) {
  test(`HUNT-2408: the ${field} typed and undone with Escape is no wall: the next Enter closes the footprint`, async ({ app, page }) => {
    await app.open();
    await page.locator("header").getByRole("button", { name: cs("lib.new") }).click();
    const dlg = page.getByRole("dialog", { name: cs("new.title") });
    await dlg.getByLabel(cs("job.name")).fill("Kreslená " + field);
    await dlg.getByRole("tab", { name: cs("new.draw") }).click();
    await dlg.getByRole("button", { name: cs("new.create") }).click();
    const draw = page.getByRole("toolbar", { name: cs("draw.title") });
    await expect(draw).toBeVisible();
    const id = (await listProjects())[0].id as string;
    await clickPlan(page, 0, 0);
    const len = draw.getByLabel(cs("draw.length"));
    const angle = draw.getByTestId("draw-angle");
    for (const [l, a] of [["8", "0"], ["6", "90"], ["8", "180"]]) {
      await len.fill(l);
      await angle.fill(a);
      await angle.press("Enter");
    }
    await expect(draw).toContainText(cs("draw.points", { n: 4 }));
    const input = field === "length" ? len : angle;
    await input.click();
    await page.keyboard.press("Control+A");
    await page.keyboard.type(field === "length" ? "3" : "45");
    await page.keyboard.press("Escape");
    await expect(input).toHaveValue(field === "length" ? "8,00" : "180");
    await input.click();
    await page.keyboard.press("Enter");
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges.map((e: any) => [e.start.x, e.start.y])).toEqual([
      [0, 0],
      [8, 0],
      [8, 6],
      [0, 6],
    ]);
  });
}

// ---- The AI settings card above the wall bar (HUNT-2409).

test("HUNT-2409: the AI's settings card in the editor sits above the roof definition bar: Next wall is pressed with the mouse", async ({ app, page, mcp }) => {
  await page.setViewportSize({ width: 1360, height: 860 });
  await createExample("hip", "Karta");
  await openEditor(app, "Karta");
  await firstArea(page);
  await mcp.call("update_settings", { roof_defaults: { pitch_deg: 33 }, summary: "Defaults as the user asked" });
  const card = page.locator("section.card[role=status]");
  await expect(card).toBeVisible();
  const def = bar(page, "def.title");
  const next = def.getByRole("button", { name: cs("def.next") });
  const c = (await card.boundingBox())!;
  const d = (await def.boundingBox())!;
  expect(c.y + c.height, "the card ends above the bar").toBeLessThanOrEqual(d.y + 1);
  // A real mouse press on Next wall reaches it.
  const n = (await next.boundingBox())!;
  await page.mouse.click(n.x + n.width / 2, n.y + n.height / 2);
  await expect(def.locator(".which strong")).toHaveText(cs("def.wall", { n: 1 }));
  const n2 = (await next.boundingBox())!;
  const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest("button")?.getAttribute("aria-label") ?? "", [n2.x + n2.width / 2, n2.y + n2.height / 2]);
  expect(hit).toBe(cs("def.next"));
});

// ---- The deducted line keeps its place (UI-2404).

test("UI-2404: while the breakdown of an edit is out, the deducted line keeps its place, marked as waiting", async ({ app, page, mcp }) => {
  const id = await createExample("gable", "Odečteno");
  await openEditor(app, "Odečteno");
  await firstArea(page);
  await mcp.call("add_object", { id, summary: "chimney", kind: "chimney", x: 3, y: 2, width: 0.6, depth: 0.6 });
  await waitForProject(id, (p) => p.chimneys.length === 1);
  const accept = page.getByRole("button", { name: cs("review.accept"), exact: true }).first();
  await accept.click();
  await expect(accept).toHaveCount(0);
  await page.getByRole("tab", { name: cs("dock.results") }).click();
  const results = page.locator(".results");
  const line = results.getByTestId("res-deducted");
  await expect(line).toBeVisible();
  const hero = results.locator(".hero");
  const h0 = (await hero.boundingBox())!.height;
  const gate = await hold(page, "calc_breakdown");
  await selectWall(page, 0);
  const pitch = bar(page, "def.title").getByLabel(cs("edge.pitch")).first();
  await pitch.fill("42");
  await pitch.press("Enter");
  await expect.poll(() => gate.held()).toBeGreaterThan(0);
  const waiting = results.getByTestId("res-deducted-waiting");
  await expect(waiting).toBeVisible();
  await expect(waiting).toHaveAttribute("aria-busy", "true");
  expect(Math.abs((await hero.boundingBox())!.height - h0)).toBeLessThanOrEqual(1);
  gate.release();
  await expect(line).toBeVisible();
  await expect(waiting).toHaveCount(0);
  await waitForProject(id, (p) => p.parts[0].edges[0].pitch_deg === 42);
});

// ---- The AI's change notes clear of the plan's hint line (UI-2407).

test("UI-2407: in the AI review at 600x420 the plan's change notes lie clear of the hint line", async ({ app, page, mcp }) => {
  await page.setViewportSize({ width: 600, height: 420 });
  const id = await createExample("l-shape", "Do L");
  await app.open({ locale: "de", theme: "dark" });
  await app.openJob("Do L");
  await firstArea(page);
  await mcp.call("update_edges", { id, part: 0, changes: [{ index: 0, pitch_deg: 30 }, { index: 1, gable: true }], summary: "Pitch and gable from the drawing" });
  const notes = page.getByTestId("wall-note");
  await expect(notes.first()).toBeVisible();
  const hint = page.getByTestId("plan-hint");
  await expect(hint).toBeVisible();
  const h = (await hint.boundingBox())!;
  const boxes = await notes.evaluateAll((ts) => ts.map((t) => {
    const r = t.getBoundingClientRect();
    return { text: t.textContent ?? "", x0: r.left, y0: r.top, x1: r.right, y1: r.bottom };
  }));
  expect(boxes.length).toBeGreaterThan(0);
  for (const b of boxes) {
    const over = b.y1 > h.y && b.y0 < h.y + h.height && b.x1 > h.x && b.x0 < h.x + h.width;
    expect(over, `${b.text} under the hint`).toBe(false);
  }
});
