// Audit round 24, half B: Enter while drawing, long job texts in the library
// and the editor header, the More panel's rows, a stale Workings tab and
// Export preview, gable walls and their pitch breaks, and small layout fixes.
// Waits are on the saved file, a shown value, a held route or the state of a
// control; no sleeps.
import fs from "node:fs";
import path from "node:path";
import { bar, clickPlan, firstArea, openEditor } from "../support/editor";
import { bridge, createExample, expect, listProjects, loadProject, scratchFile, test, waitForProject, writeOldJob } from "../support/fixtures";
import { REPO_DIR } from "../support/env";
import { cs } from "../support/i18n";
import { hold } from "../support/review";

// TECTORA_SHOTS=<folder>/ saves a screenshot after each test (fix evidence).
test.afterEach(async ({ page }, info) => {
  const dir = process.env.TECTORA_SHOTS;
  if (!dir) return;
  const id = info.title.match(/(HUNT|UX|UI|ERR|MATH|TEST|ARCH)-\d+/)?.[0] ?? "r24";
  const n = info.title.replace(/[^a-z0-9]+/gi, "-").slice(0, 40);
  await page.screenshot({ path: `${dir}r24-${id}-${n}-${process.env.TECTORA_SHOTS_TAG ?? "after"}.png`, timeout: 10_000 }).catch(() => {});
});

async function newDrawnJob(app: import("../support/fixtures").App) {
  const page = app.page;
  await app.open();
  await page.locator("header").getByRole("button", { name: cs("lib.new") }).click();
  const dlg = page.getByRole("dialog", { name: cs("new.title") });
  await dlg.getByLabel(cs("job.name")).fill("Kreslená");
  await dlg.getByRole("tab", { name: cs("new.draw") }).click();
  await dlg.getByRole("button", { name: cs("new.create") }).click();
  const draw = page.getByRole("toolbar", { name: cs("draw.title") });
  await expect(draw).toBeVisible();
  return { draw, id: (await listProjects())[0].id as string };
}

// ---- Enter while drawing (UX-2303, owner decision 4).

test.describe("Enter while drawing", () => {
  test("UX-2303: Enter in the angle field adds a typed wall, and closes when nothing was typed since", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    const len = draw.getByLabel(cs("draw.length"));
    const angle = draw.getByTestId("draw-angle");
    for (const [l, a] of [["8,5", "0"], ["6", "90"], ["8,5", "180"]]) {
      await len.fill(l);
      await angle.fill(a);
      await angle.press("Enter");
    }
    await expect(draw).toContainText(cs("draw.points", { n: 4 }));
    // Nothing typed since the third wall: Enter closes, it adds no fourth 8,5 m wall.
    await angle.press("Enter");
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges.map((e: any) => [e.start.x, e.start.y])).toEqual([
      [0, 0],
      [8.5, 0],
      [8.5, 6],
      [0, 6],
    ]);
  });

  test("UX-2303: Enter in the length field adds the typed wall, and closes when nothing was typed since", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    const len = draw.getByLabel(cs("draw.length"));
    const angle = draw.getByTestId("draw-angle");
    for (const [l, a] of [["8", "0"], ["6", "90"], ["5", "180"]]) {
      await len.fill(l);
      await angle.fill(a);
      await angle.press("Enter");
    }
    await expect(draw).toContainText(cs("draw.points", { n: 4 }));
    // A length typed: Enter in the length field adds that wall (in the angle shown).
    await len.fill("3");
    await len.press("Enter");
    await expect(draw).toContainText(cs("draw.points", { n: 5 }));
    // Nothing typed since: Enter in the length field closes.
    await len.press("Enter");
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges.map((e: any) => [e.start.x, e.start.y])).toEqual([
      [0, 0],
      [8, 0],
      [8, 6],
      [3, 6],
      [0, 6],
    ]);
  });
});

// ---- Long job texts (HUNT-2303, owner decision 5): cut on screen, whole in the file and the title.

test("HUNT-2303: a 500-character job number, customer and address do not push the library's columns out or run over the editor's header", async ({ app, page }) => {
  const id = await createExample("gable", "Dlouhé číslo");
  await createExample("hip", "Krátká");
  const number = "2026-" + "0".repeat(495);
  const customer = "Zákazník ".repeat(55).trim();
  const address = "Ulice ".repeat(80).trim();
  const p = await loadProject(id);
  p.job.number = number;
  p.job.customer = customer;
  p.job.address = address;
  writeOldJob(id, p);
  await app.open();
  const table = page.locator("table");
  await expect(table.getByText("Krátká")).toBeVisible();
  const row = table.locator("tbody tr", { hasText: "Dlouhé číslo" });
  await expect(row.locator(".c-number [title]")).toHaveAttribute("title", number);
  await expect(row.locator(".c-customer [title]")).toHaveAttribute("title", customer);
  await expect(row.locator(".c-name small")).toHaveAttribute("title", address);
  // No sideways scroll: every column of every job stays in view.
  const fit = await page.evaluate(() => {
    const t = document.querySelector("table")!;
    const box = t.parentElement!;
    let el: HTMLElement | null = box;
    while (el && getComputedStyle(el).overflowX !== "auto" && getComputedStyle(el).overflowX !== "scroll") el = el.parentElement;
    const scroller = el ?? document.scrollingElement!;
    return { sw: scroller.scrollWidth, cw: scroller.clientWidth, tw: t.getBoundingClientRect().width };
  });
  expect(fit.sw, JSON.stringify(fit)).toBeLessThanOrEqual(fit.cw);
  for (const col of ["c-status", "c-mod", "num"]) await expect(row.locator(`td.${col}`)).toBeInViewport();
  // The file keeps the whole text.
  expect((await loadProject(id)).job.number).toBe(number);

  await openEditor(app, "Dlouhé číslo");
  const badge = page.getByTestId("editor-jobno");
  await expect(badge).toHaveAttribute("title", number);
  const header = await page.evaluate(() => {
    const h = document.querySelector(".editor > header") as HTMLElement;
    const b = document.querySelector('[data-testid="editor-jobno"]')!.getBoundingClientRect();
    const ai = h.querySelector(".ai-pill")!.getBoundingClientRect();
    return { sw: h.scrollWidth, cw: h.clientWidth, badgeRight: b.right, aiLeft: ai.left };
  });
  expect(header.sw, JSON.stringify(header)).toBeLessThanOrEqual(header.cw);
  expect(header.badgeRight, JSON.stringify(header)).toBeLessThanOrEqual(header.aiLeft);
  expect(app.errors).toEqual([]);
});

// ---- Pitch breaks on a gable wall (UX-2301, owner decision 1).

async function pickWall(page: import("@playwright/test").Page, index: number) {
  const def = bar(page, "def.title");
  await page.locator(".view .wrap > svg g.edge line.hit").nth(index).dispatchEvent("pointerdown", { button: 0 });
  await expect(def.locator(".which strong")).toHaveText(cs("def.wall", { n: index + 1 }));
  return def;
}

/** The roof area in the status bar, NaN while its calculation is out. */
async function statusArea(page: import("@playwright/test").Page): Promise<number> {
  const el = page.getByTestId("status-area");
  if ((await el.count()) === 0 || (await el.getAttribute("aria-busy")) === "true") return NaN;
  const text = (await el.locator("b").textContent()) ?? "";
  return Number(text.replace("m²", "").replace(/[\s\u00a0\u202f]/g, "").replace(",", "."));
}

/** The status bar shows the core's roof area of the saved job (class 2:
 *  every edit recalculates; r25 TEST-2403). */
async function barMatchesCore(page: import("@playwright/test").Page, id: string, what: string) {
  const core = async () => (await bridge<any>("calc", { project: await loadProject(id) })).totals.roof_area as number;
  await expect
    .poll(async () => Math.abs((await statusArea(page)) - (await core())), { message: what, timeout: 10_000 })
    .toBeLessThan(0.01);
}

test.describe("pitch breaks on a gable (UX-2301)", () => {
  test("UX-2301: an eave with a break made a gable keeps no break; Undo brings it back", async ({ app, page }) => {
    const id = await createExample("hip", "R24 zlom štít");
    const p = await loadProject(id);
    p.parts[0].edges[1].breaks = [{ height: 4.5, pitch_deg: 18 }];
    await bridge("save_project", { id, project: p });
    await openEditor(app, "R24 zlom štít");
    await firstArea(page);
    await barMatchesCore(page, id, "with the break");
    const def = await pickWall(page, 1);
    await expect(def.getByRole("button", { name: cs("edge.removeBreak") })).toHaveCount(1);
    await def.getByRole("radio", { name: cs("edge.gable") }).click();
    const g = await waitForProject(id, (x) => x.parts[0].edges[1].pitch_deg === 90);
    expect(g.parts[0].edges[1].breaks ?? []).toEqual([]);
    await barMatchesCore(page, id, "a gable without the break");
    await expect(def.getByRole("button", { name: cs("edge.removeBreak") })).toHaveCount(0);
    await page.locator("body").press("ControlOrMeta+z");
    const back = await waitForProject(id, (x) => x.parts[0].edges[1].pitch_deg !== 90);
    expect(back.parts[0].edges[1].breaks).toEqual([{ height: 4.5, pitch_deg: 18 }]);
    await barMatchesCore(page, id, "undone: the break back");
    expect(app.errors).toEqual([]);
  });

  test("UX-2301: unticking a gable's half-hip drops the breaks above it", async ({ app, page }) => {
    const id = await createExample("half-hip", "R24 polovalba zlom");
    const p = await loadProject(id);
    const w = p.parts[0].edges.findIndex((e: any) => e.half_hip);
    p.parts[0].edges[w].breaks = [{ height: 4.5, pitch_deg: 70 }];
    // A stored job: the save now refuses a new break at or below the half-hip (r25 M-HHB).
    writeOldJob(id, p);
    await openEditor(app, "R24 polovalba zlom");
    await firstArea(page);
    await barMatchesCore(page, id, "half-hip with a break");
    const def = await pickWall(page, w);
    await def.getByRole("checkbox", { name: cs("edge.halfHip") }).uncheck();
    const after = await waitForProject(id, (x) => !x.parts[0].edges[w].half_hip);
    expect(after.parts[0].edges[w].breaks ?? []).toEqual([]);
    await barMatchesCore(page, id, "a plain gable");
    expect(app.errors).toEqual([]);
  });

  test("UX-2301: a break stored on a plain gable is shown in the bar and can be removed; no new one is offered there", async ({ app, page }) => {
    const id = await createExample("gable", "R24 štít se zlomem");
    const p = await loadProject(id);
    p.parts[0].edges[1].breaks = [{ height: 4, pitch_deg: 20 }];
    writeOldJob(id, p);
    await openEditor(app, "R24 štít se zlomem");
    await firstArea(page);
    await barMatchesCore(page, id, "a gable with a stored break");
    const def = await pickWall(page, 1);
    const remove = def.getByRole("button", { name: cs("edge.removeBreak") });
    await expect(remove).toHaveCount(1);
    await expect(def.getByRole("button", { name: cs("edge.addBreak"), exact: true })).toHaveCount(0);
    await remove.click();
    const after = await waitForProject(id, (x) => (x.parts[0].edges[1].breaks ?? []).length === 0);
    expect(after.parts[0].edges[1].pitch_deg).toBe(90);
    await barMatchesCore(page, id, "the break removed");
    await expect(remove).toHaveCount(0);
    expect(app.errors).toEqual([]);
  });

  test("TEST-2403: the context menu's Make gable drops the break and the roof follows; Undo brings both back", async ({ app, page }) => {
    const id = await createExample("hip", "R25 menu štít");
    const p = await loadProject(id);
    p.parts[0].edges[1].breaks = [{ height: 4.5, pitch_deg: 18 }];
    await bridge("save_project", { id, project: p });
    await openEditor(app, "R25 menu štít");
    await firstArea(page);
    await barMatchesCore(page, id, "with the break");
    const a0 = await statusArea(page);
    const box = (await page.locator(".view .wrap > svg g.edge line.hit").nth(1).boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2, { button: "right" });
    await page.getByRole("menuitem", { name: cs("menu.makeGable") }).click();
    const g = await waitForProject(id, (x) => x.parts[0].edges[1].pitch_deg === 90);
    expect(g.parts[0].edges[1].breaks ?? []).toEqual([]);
    await barMatchesCore(page, id, "a gable without the break");
    expect(Math.abs((await statusArea(page)) - a0)).toBeGreaterThan(0.5);
    await page.locator("body").press("ControlOrMeta+z");
    const back = await waitForProject(id, (x) => x.parts[0].edges[1].pitch_deg !== 90);
    expect(back.parts[0].edges[1].breaks).toEqual([{ height: 4.5, pitch_deg: 18 }]);
    await barMatchesCore(page, id, "undone: the break back");
    expect(await statusArea(page)).toBeCloseTo(a0, 2);
    expect(app.errors).toEqual([]);
  });
});

// ---- The O row reads the core's code groups (r25 TEST-2402).

test("TEST-2402: the Results O row is the core's code_groups.O (OL + OR as listed), not the rounded raw verge total", async ({ app, page }) => {
  const job = JSON.parse(fs.readFileSync(path.join(REPO_DIR, "crates/tectora-core/tests/support/chim_mixed.json"), "utf8"));
  const id = await createExample("gable", "R25 O řádek");
  job.name = "R25 O řádek";
  await bridge("save_project", { id, project: job });
  await openEditor(app, "R25 O řádek");
  await firstArea(page);
  const r = await bridge<any>("calc", { project: await loadProject(id) });
  const want = r.code_groups.O as number;
  expect(Math.round(r.totals.verge_length * 100) / 100, "a job where the two differ").not.toBeCloseTo(want, 3);
  const row = page.locator(".results tr", { has: page.locator("td.code", { hasText: /^O$/ }) });
  const shown = new Intl.NumberFormat("cs-CZ", { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(want);
  await expect(row.locator("td.v")).toHaveText(`${shown} m`);
  expect(app.errors).toEqual([]);
});

// ---- Enter after typing only the angle (r25 TEST-2404: the angle field's typing counts too).

test("TEST-2404: Enter after typing only a new angle adds a wall of the length shown, and closes when nothing was typed since", async ({ app, page }) => {
  const { draw, id } = await newDrawnJob(app);
  await clickPlan(page, 0, 0);
  const len = draw.getByLabel(cs("draw.length"));
  const angle = draw.getByTestId("draw-angle");
  for (const [l, a] of [["8", "0"], ["6", "90"]]) {
    await len.fill(l);
    await angle.fill(a);
    await angle.press("Enter");
  }
  await expect(draw).toContainText(cs("draw.points", { n: 3 }));
  // Only the angle typed; the length field keeps 6.
  await expect(len).toHaveValue("6,00");
  await angle.fill("180");
  await angle.press("Enter");
  await expect(draw).toContainText(cs("draw.points", { n: 4 }));
  // Nothing typed since: Enter closes.
  await angle.press("Enter");
  await expect(draw).toHaveCount(0);
  const p = await waitForProject(id, (p) => p.parts.length === 1);
  expect(p.parts[0].edges.map((e: any) => [e.start.x, e.start.y])).toEqual([
    [0, 0],
    [8, 0],
    [8, 6],
    [2, 6],
  ]);
});

// ---- A bundle imported again (r24 UX-2306; r25 ARCH-2401, owner decision 6).

test.describe("a bundle imported again", () => {
  for (const number of ["Z-25", ""]) {
    test(`ARCH-2401: a bundle imported again is a named copy, and the notice names the number only when there is one (${number || "none"})`, async ({ app, page }) => {
      const id = await createExample("t-shape", "R25 balík");
      const p = await loadProject(id);
      p.job.number = number;
      await bridge("save_project", { id, project: p });
      const file = scratchFile(`bundle-${number || "none"}/R25 balík.tectorajob`, "");
      await bridge("export_job", { id, path: file });
      await app.open();
      await app.answerFileDialog(file);
      await page.getByRole("button", { name: cs("home.importJob") }).click();
      await expect(page.locator(".editor input.title")).toHaveValue("R25 balík (2)");
      const key = number ? "home.importedCopy" : "home.importedCopyNoNumber";
      await expect(app.toasts().filter({ hasText: cs(key, { name: "R25 balík (2)" }) })).toHaveCount(1);
      const list = await listProjects();
      expect(list.map((j: any) => j.name).sort()).toEqual(["R25 balík", "R25 balík (2)"]);
      const copy = list.find((j: any) => j.name === "R25 balík (2)");
      await barMatchesCore(page, copy.id, "the copy opens calculated");
      expect((await loadProject(id)).name, "the first job is untouched").toBe("R25 balík");
      expect(app.errors).toEqual([]);
    });
  }
});

// ---- A stale Workings tab (ERR-2302).

test.describe("Workings while its calculation is out (ERR-2302)", () => {
  async function workings(app: import("../support/fixtures").App, page: import("@playwright/test").Page, name: string) {
    const id = await createExample("gable", name);
    await openEditor(app, name);
    await app.saved();
    await page.locator("aside .tabs").getByRole("tab", { name: cs("dock.breakdown") }).click();
    const bd = page.getByRole("region", { name: cs("bd.title") });
    await expect(bd.locator("h4.part")).toHaveCount(1);
    await expect(page.locator("text.face-no").first()).toBeVisible();
    return { id, bd };
  }

  test("ERR-2302: after an edit the old figures are marked until the answer, and the plan has no face numbers of the old roof", async ({ app, page }) => {
    const { id, bd } = await workings(app, page, "R24 postup");
    const before = (await bd.locator("h4.part b").textContent()) ?? "";
    const held = await hold(page, "calc_breakdown");
    const def = await pickWall(page, 0);
    const pitch = def.getByLabel(cs("edge.pitch")).first();
    await pitch.fill("25");
    await pitch.press("Enter");
    await waitForProject(id, (p) => p.parts[0].edges[0].pitch_deg === 25);
    await expect.poll(() => held.held()).toBeGreaterThan(0);
    await expect(bd.getByTestId("bd-stale")).toBeVisible();
    await expect(bd).toHaveAttribute("aria-busy", "true");
    await expect(page.locator("text.face-no")).toHaveCount(0);
    held.release();
    await expect(bd.getByTestId("bd-stale")).toHaveCount(0);
    await expect(bd.locator("h4.part b")).not.toHaveText(before);
    await expect(page.locator("text.face-no").first()).toBeVisible();
    expect(app.errors).toEqual([]);
  });

  test("ERR-2302: a failed breakdown drops the old figures and the old face numbers", async ({ app, page }) => {
    const { id, bd } = await workings(app, page, "R24 postup chyba");
    await page.route("**/calc_breakdown", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ err: { code: "too_complex", detail: "e2e: breakdown failed" } }) }));
    const def = await pickWall(page, 0);
    const pitch = def.getByLabel(cs("edge.pitch")).first();
    await pitch.fill("35");
    await pitch.press("Enter");
    await waitForProject(id, (p) => p.parts[0].edges[0].pitch_deg === 35);
    await expect(bd).toContainText(cs("bd.error"));
    await expect(bd.locator("h4.part")).toHaveCount(0);
    await expect(page.locator("text.face-no")).toHaveCount(0);
    app.errors.length = 0;
  });
});

// ---- A stale Export preview (ERR-2303).

test("ERR-2303: while the preview of a changed job is out, the old list is marked and Copy, PNG and PDF wait for the answer", async ({ app, page, mcp }) => {
  const id = await createExample("gable", "R24 export");
  await openEditor(app, "R24 export");
  await app.saved();
  await app.toolbar(cs("tool.export")).click();
  const dlg = page.getByRole("dialog", { name: cs("export.title") });
  await expect(dlg.getByTestId("export-list")).not.toBeEmpty();
  const copy = dlg.getByRole("button", { name: cs("export.copyList") });
  await expect(copy).toBeEnabled();
  const before = await dlg.getByTestId("export-list").textContent();
  const held = await hold(page, "export_preview");
  await mcp.call("update_edges", { id, changes: [{ all: true, pitch_deg: 25 }], summary: "Sklon 25°" });
  await expect.poll(() => held.held(), { timeout: 10_000 }).toBeGreaterThan(0);
  await expect(dlg.getByTestId("export-stale")).toBeVisible();
  await expect(copy).toBeDisabled();
  for (const name of ["PNG", "PDF"]) await expect(dlg.getByRole("button", { name, exact: true })).toBeDisabled();
  await expect(dlg.getByRole("button", { name: cs("export.copyImage") })).toBeDisabled();
  held.release();
  await expect(dlg.getByTestId("export-stale")).toHaveCount(0);
  await expect(copy).toBeEnabled();
  await expect(dlg.getByTestId("export-list")).not.toHaveText(before ?? "");
  expect(app.errors).toEqual([]);
});

// ---- A long tower label in Workings (UI-2303).

test("UI-2303: a long tower label is cut in the Workings deductions, whole in the title, and each figure keeps its unit on one line", async ({ app, page, mcp }) => {
  const id = await createExample("hip", "R24 dlouhá věž");
  const label = "Kaple svatého Jana Nepomuckého ".repeat(6).trim();
  await mcp.call("set_tower", { id, summary: "tower", center: [6, 4], width: 2, base_height: 12, label, tiers: [{ rise: 2, top_width: 0 }] });
  await mcp.call("add_object", { id, summary: "chimney", kind: "chimney", x: 3, y: 2, width: 0.6, depth: 0.6 });
  await bridge("accept_changes", { id }).catch(() => {});
  await app.open({ prefs: { followAi: false } });
  await app.openJob("R24 dlouhá věž");
  await page.locator("aside .tabs").getByRole("tab", { name: cs("dock.breakdown") }).click();
  const bd = page.getByRole("region", { name: cs("bd.title") });
  const row = bd.locator("tr", { has: page.locator("td.name") }).filter({ hasText: "Kaple" });
  await expect(row).toHaveCount(1);
  const name = row.locator("td.name");
  await expect(name).toHaveAttribute("title", new RegExp(label.slice(-20)));
  expect(((await name.textContent()) ?? "").length).toBeLessThan(label.length);
  for (const v of await bd.locator("td.v").all()) {
    // The text's own lines (the cell itself is as tall as its row).
    const lines = await v.evaluate((el) => {
      const r = document.createRange();
      r.selectNodeContents(el);
      return new Set([...r.getClientRects()].map((q) => Math.round(q.top))).size;
    });
    expect(lines, (await v.textContent()) ?? "").toBeLessThanOrEqual(1);
  }
  expect(app.errors).toEqual([]);
});

// ---- The round-roof helper's segments field (UI-2305).

test("UI-2305: the round-roof helper's segments field and its ▲▼ stay inside their column, clear of the preview", async ({ app, page }) => {
  await createExample("hip", "R24 oblá");
  await openEditor(app, "R24 oblá");
  const def = await pickWall(page, 0);
  await def.getByRole("button", { name: cs("round.button") }).click();
  const dlg = page.getByRole("dialog", { name: cs("round.title") });
  await expect(dlg).toBeVisible();
  const box = await dlg.locator(".fields").evaluate((f) => {
    const lbl = [...f.querySelectorAll("label")].at(-1)!;
    const input = lbl.querySelector("input")!.getBoundingClientRect();
    const spin = lbl.querySelector(".num-spin")?.getBoundingClientRect() ?? null;
    const preview = f.parentElement!.querySelector(".preview")!.getBoundingClientRect();
    return { inputRight: input.right, spinRight: spin?.right ?? null, spinLeft: spin?.left ?? null, inputLeft: input.left, previewLeft: preview.left };
  });
  expect(box.spinRight, JSON.stringify(box)).not.toBeNull();
  expect(box.inputRight, JSON.stringify(box)).toBeLessThanOrEqual(box.previewLeft);
  expect(box.spinRight!, JSON.stringify(box)).toBeLessThanOrEqual(box.inputRight + 0.5);
  expect(box.spinLeft!, JSON.stringify(box)).toBeGreaterThanOrEqual(box.inputLeft);
});

// ---- Focus of a dialog opened from the plan (UI-2304).

test("UI-2304: the dormer dialog opened by a double click on the plan takes the focus, as the tower dialog does", async ({ app, page, mcp }) => {
  const id = await createExample("hip", "R24 fokus");
  await mcp.call("add_dormer", { id, kind: "gable", start: [4.4, 0.3], width: 1.6, summary: "dormer" });
  await bridge("accept_changes", { id }).catch(() => {});
  await app.open({ prefs: { followAi: false } });
  await app.openJob("R24 fokus");
  const area = page.locator("path.dormer-area").first();
  await expect(area).toBeVisible();
  const b = (await area.boundingBox())!;
  await page.mouse.dblclick(b.x + b.width / 2, b.y + b.height / 2);
  const dlg = page.getByRole("dialog");
  await expect(dlg).toBeVisible();
  await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('[role="dialog"]'))).toBe(true);
  // Still there a moment later: nothing of the press takes it back.
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  expect(await page.evaluate(() => !!document.activeElement?.closest('[role="dialog"]'))).toBe(true);
  expect(app.errors).toEqual([]);
});

// ---- A problem strip appearing above the plan (UI-2306).

test("UI-2306: with More open, a problem strip above the plan leaves every corner in view and clear of the plan's hint", async ({ app, page }) => {
  await page.setViewportSize({ width: 1360, height: 860 });
  const id = await createExample("gable", "R24 pruh");
  const p = await loadProject(id);
  p.parts[0].edges[0].breaks = [{ height: 4.5, pitch_deg: 20 }];
  await bridge("save_project", { id, project: p });
  await app.open({ prefs: { wallMore: true } });
  await app.openJob("R24 pruh");
  const def = await pickWall(page, 0);
  const corners = async () => {
    const svg = (await page.locator(".view .wrap > svg").first().boundingBox())!;
    const hint = await page.getByTestId("plan-hint").boundingBox();
    const ys = await page.locator("circle.vertex").evaluateAll((cs) => cs.map((c) => c.getBoundingClientRect()).map((r) => [r.top, r.bottom]));
    return { svg, hintTop: hint?.y ?? svg.y + svg.height, ys };
  };
  const before = await corners();
  for (const [t, b] of before.ys) expect(b, JSON.stringify(before)).toBeLessThanOrEqual(before.hintTop);
  await expect(page.locator(".warn-bar")).toHaveCount(0);
  // Round 25: the bar refuses an eave above the wall's break (the core's
  // wall rules), so the strip comes from a job saved outside with that eave.
  const eave = def.getByTestId("eave-height");
  await eave.fill("5");
  await eave.press("Enter");
  await expect(eave).toHaveAttribute("aria-invalid", "true");
  expect((await loadProject(id)).parts[0].edges[0].eave_height).not.toBe(5);
  const outside = await loadProject(id);
  outside.parts[0].edges[0].eave_height = 5;
  writeOldJob(id, outside);
  await waitForProject(id, (x) => x.parts[0].edges[0].eave_height === 5);
  await expect(page.locator(".warn-bar").first()).toBeVisible();
  await expect.poll(async () => (await corners()).svg.y).toBeGreaterThan(before.svg.y + 10);
  const after = await corners();
  for (const [t, b] of after.ys) {
    expect(t, JSON.stringify(after)).toBeGreaterThanOrEqual(after.svg.y);
    expect(b, JSON.stringify(after)).toBeLessThanOrEqual(after.hintTop);
  }
  app.errors.length = 0;
});

// ---- The review of a roof that was not calculated (UX-2304).

test("UX-2304: an AI save that repairs a roof the core did not calculate reads — → in the banner, also with a tower on it", async ({ app, page, mcp }) => {
  const id = await createExample("t-shape", "R24 nespočítaná");
  await mcp.call("set_tower", { id, summary: "tower", center: [6, 4], width: 2, base_height: 12, tiers: [{ rise: 2, top_width: 0 }] });
  const p = await loadProject(id);
  const w = p.parts[0].edges.findIndex((e: any) => e.pitch_deg === 90);
  expect(w, "the example has a gable wall").toBeGreaterThanOrEqual(0);
  p.parts[0].edges[w].half_hip = { height: 1.5, pitch_deg: 50 };
  // A stored job: the save now refuses a new half-hip below the eave (r25 wall rules).
  writeOldJob(id, p);
  const failed = await bridge<any>("calc", { project: await loadProject(id) });
  expect(failed.parts.some((x: any) => !x.result || x.error || x.failure), JSON.stringify(failed).slice(0, 400)).toBe(true);
  await bridge("accept_changes", { id }).catch(() => {});
  await app.open({ prefs: { followAi: false } });
  await app.openJob(p.name);
  await mcp.call("update_edges", { id, summary: "half-hip 5 m", changes: [{ index: w, half_hip: { height: 5, pitch_deg: 50 } }] });
  const banner = page.locator(".review-figures");
  await expect(banner).toContainText(/— →/);
  await expect(banner).not.toContainText(/\(\+/);
  expect(app.errors).toEqual([]);
});
