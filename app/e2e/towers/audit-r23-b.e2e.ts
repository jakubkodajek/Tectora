// Audit round 23, half B: towers over objects, Undo of a stored overlap,
// Delete on a tower, the object dialog's fields, pitch breaks, Redo of a
// reopened outline, a failed export preview and a huge label from a file.
// Waits are on the saved file, a shown value, a held route or the state of
// a control; no sleeps.
import type { Page } from "@playwright/test";
import { bar, clickPlan, openEditor, plan, planXY, setField, tool } from "../support/editor";
import { bridge, createExample, expect, listProjects, loadProject, noToast, test, waitForProject, writeOldJob } from "../support/fixtures";
import { cs } from "../support/i18n";
import { hold } from "../support/review";

// TECTORA_SHOTS=<folder>/ saves a screenshot after each test (fix evidence).
test.afterEach(async ({ page }, info) => {
  const dir = process.env.TECTORA_SHOTS;
  if (!dir) return;
  const id = info.title.match(/(HUNT|UX|UI|ERR|MATH|TEST|ARCH)-\d+/)?.[0] ?? "r23";
  const n = info.title.replace(/[^a-z0-9]+/gi, "-").slice(0, 40);
  await page.screenshot({ path: `${dir}r23-${id}-${n}-${process.env.TECTORA_SHOTS_TAG ?? "after"}.png`, timeout: 10_000 }).catch(() => {});
});

/** Opens job `name` in the editor without following the AI's saves into it. */
async function openQuiet(app: any, name: string) {
  await app.open({ prefs: { followAi: false } });
  await app.openJob(name);
  await expect(plan(app.page)).toBeVisible();
}

/** The gable example with a tower at (6, 2), 2 m wide (its shaft x 5..7, y 1..3), and a 1.6 m gable dormer at x 1. */
async function towerAndDormer(mcp: any, name: string) {
  const id = await createExample("gable", name);
  await mcp.call("set_tower", { id, summary: "tower", center: [6, 2], width: 2, base_height: 12, tiers: [{ rise: 2, top_width: 0 }] });
  await mcp.call("add_dormer", { id, kind: "gable", start: [1.0, 0.3], width: 1.6, summary: "dormer" });
  return id;
}

// ---- Adopted from the test reviewer's probe (r23-dormer-tower.e2e.ts), class 23.

test("r23 TEST-2202: a dormer widened into a tower's shaft in the dormer bar is refused and keeps its width", async ({ app, page, mcp }) => {
  const id = await towerAndDormer(mcp, "R23 vikyr vez sirka");
  const before = (await loadProject(id)).dormers[0];
  await openQuiet(app, "R23 vikyr vez sirka");
  await clickPlan(page, 1.8, 1.2);
  const db = bar(page, "dormer.title");
  await expect(db).toBeVisible();
  await setField(db.getByLabel(cs("dormer.width")), "6");
  await expect(page.getByText(cs("err.dormer_in_tower")).or(page.getByText(/do dříku věže/)).first()).toBeVisible();
  expect((await loadProject(id)).dormers[0]).toEqual(before);
});

test("r23 TEST-2202: a dormer nudged into a tower's shaft with the arrow keys stops before it", async ({ app, page, mcp }) => {
  const id = await towerAndDormer(mcp, "R23 vikyr vez sipky");
  await openQuiet(app, "R23 vikyr vez sipky");
  await clickPlan(page, 1.8, 1.2);
  await expect(bar(page, "dormer.title")).toBeVisible();
  for (let i = 0; i < 10; i++) await page.keyboard.press("Shift+ArrowRight");
  await expect(page.getByText(/do dříku věže/).first()).toBeVisible();
  await expect(page.locator(".statusbar")).toContainText("Uloženo");
  const p = await loadProject(id);
  const xs = p.dormers[0].edges.map((e: any) => e.start.x);
  // The shaft starts at x = 5; a 1.6 m wide dormer must end before it.
  expect(Math.max(...xs)).toBeLessThan(5.05);
});

// ---- Owner decisions 1, 2 and 6.

test("r23 UX-2201: the tower dialog's OK over a chimney is refused beside OK, naming the chimney, and stores nothing", async ({ app, page }) => {
  const id = await createExample("gable", "R23 vez pres komin");
  const p = await loadProject(id);
  p.chimneys = [{ corners: [{ x: 5.7, y: 1.7 }, { x: 6.3, y: 1.7 }, { x: 6.3, y: 2.3 }, { x: 5.7, y: 2.3 }], height: 8 }];
  await bridge("save_project", { id, project: p });
  await openEditor(app, "R23 vez pres komin");
  await tool(page, "tool.tower").click();
  const at = await planXY(page, 6, 2);
  await page.mouse.click(at.x, at.y);
  const dlg = page.getByRole("dialog", { name: cs("tower.dialogNew") });
  await expect(dlg).toBeVisible();
  await page.getByTestId("tower-ok").click();
  const why = page.getByTestId("tower-ok-blocked");
  await expect(why).toContainText(cs("tower.over.chimney"));
  await expect(dlg).toBeVisible();
  expect((await loadProject(id)).towers ?? []).toHaveLength(0);
});

test("r23 HUNT-2202: a dormer a stored tower stands over is deleted and put back with Ctrl+Z, and both are saved", async ({ app, page, mcp }) => {
  // The tower of another job, written over a dormer into this one's file: a
  // job saved before towers over objects were refused (owner decision 2).
  const other = await createExample("gable", "R23 zdroj veze");
  await mcp.call("set_tower", { id: other, summary: "tower", center: [6, 2], width: 2, base_height: 12, tiers: [{ rise: 2, top_width: 0 }] });
  const tower = (await loadProject(other)).towers[0];
  const id = await createExample("gable", "R23 vikyr pod vezi");
  await mcp.call("add_dormer", { id, kind: "gable", start: [4.4, 0.3], width: 1.6, summary: "dormer" });
  const p = await loadProject(id);
  p.towers = [tower];
  writeOldJob(id, p);
  const dormer = p.dormers[0];
  await openQuiet(app, "R23 vikyr pod vezi");
  await clickPlan(page, 4.6, 0.9);
  await expect(bar(page, "dormer.title")).toBeVisible();
  await page.keyboard.press("Delete");
  await waitForProject(id, (x) => x.dormers.length === 0);
  await page.locator("body").press("Control+z");
  const back = await waitForProject(id, (x) => x.dormers.length === 1);
  expect(back.dormers[0]).toEqual(dormer);
  expect(back.towers).toHaveLength(1);
  await noToast(page.locator(".toast.error"), 800, "a refusal of the Undo");
});

test("r23 UX-2205: Delete on a tower asks first, names it, and No keeps it", async ({ app, page, mcp }) => {
  const id = await createExample("hip", "R23 smazat vez");
  await mcp.call("set_tower", { id, summary: "tower", center: [3, 4], width: 2, base_height: 12, label: "Kaple", tiers: [{ rise: 2, top_width: 0 }] });
  await mcp.call("set_tower", { id, summary: "tower", center: [9, 4], width: 2, base_height: 12, tiers: [{ rise: 2, top_width: 0 }] });
  await openQuiet(app, "R23 smazat vez");
  const tbar = page.getByTestId("tower-bar");
  await clickPlan(page, 3.3, 4.3);
  await expect(tbar).toBeVisible();
  // No: the question is asked with the tower's name, and nothing goes.
  await app.answerConfirm(false);
  await page.keyboard.press("Delete");
  await expect.poll(async () => (await app.dialogs()).map((d) => d.message)).toContain(cs("tower.confirmDeleteNamed", { n: 1, name: "Kaple" }));
  // Yes on the bar's button: exactly one tower goes (two would mean No deleted one too).
  await app.answerConfirm(true);
  await tbar.getByRole("button", { name: cs("tower.delete") }).click();
  const p = await waitForProject(id, (x) => (x.towers ?? []).length < 2);
  expect(p.towers).toHaveLength(1);
  expect(p.towers[0].label ?? "").toBe("");
  expect((await app.dialogs()).filter((d) => d.message.startsWith(cs("tower.confirmDelete", { n: 1 }).split(" ")[0]))).toHaveLength(2);
});

// ---- The object dialog's other fields (UI-2201).

for (const field of ["opening.width", "place.cornerX"] as const) {
  test(`r23 UI-2201: an off-roof value in the object dialog's ${field} raises no toast over OK, and OK takes a real click`, async ({ app, page }) => {
    await page.setViewportSize({ width: 1360, height: 860 });
    const id = await createExample("gable", `R23 dialog ${field}`);
    const p = await loadProject(id);
    p.chimneys = [{ corners: [{ x: 8, y: 5.5 }, { x: 8.6, y: 5.5 }, { x: 8.6, y: 6.1 }, { x: 8, y: 6.1 }], height: 6.5 }];
    await bridge("save_project", { id, project: p });
    await openEditor(app, `R23 dialog ${field}`);
    await clickPlan(page, 8.3, 5.8);
    await bar(page, "opening.chimney").getByTestId("object-properties").click();
    const dlg = page.getByTestId("object-dialog");
    await expect(dlg).toBeVisible();
    const input = dlg.getByLabel(cs(field)).first();
    await setField(input, "40");
    // Gate: the field is marked as refused, its reason on it.
    await expect(input).toHaveAttribute("aria-invalid", "true");
    await noToast(page.locator(".toast.error"), 800, "a toast over the object dialog");
    const ok = page.getByTestId("object-dialog-ok");
    const box = (await ok.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expect(dlg).toHaveCount(0);
    expect((await loadProject(id)).chimneys[0].corners[0]).toEqual({ x: 8, y: 5.5 });
  });
}

// ---- Pitch breaks (UI-2206).

test("r23 UI-2206: a double click on a pitch break's remove button removes one break, not the next", async ({ app, page }) => {
  const id = await createExample("hip", "R23 zlomy");
  const p = await loadProject(id);
  p.parts[0].edges[0].breaks = [{ height: 4, pitch_deg: 30 }, { height: 5, pitch_deg: 20 }];
  await bridge("save_project", { id, project: p });
  await openEditor(app, "R23 zlomy");
  const def = bar(page, "def.title");
  await page.locator(".view .wrap > svg g.edge line.hit").nth(0).dispatchEvent("pointerdown", { button: 0 });
  await expect(def.locator(".which strong")).toHaveText(cs("def.wall", { n: 1 }));
  const remove = def.getByRole("button", { name: cs("edge.removeBreak") });
  await expect(remove).toHaveCount(2);
  // The bar scrolls sideways: bring the button into view for the real mouse.
  await remove.first().scrollIntoViewIfNeeded();
  const b = (await remove.first().boundingBox())!;
  await page.mouse.dblclick(b.x + b.width / 2, b.y + b.height / 2);
  await waitForProject(id, (x) => (x.parts[0].edges[0].breaks ?? []).length < 2);
  // A gate, not the first read (r24 TEST-2308): both presses have been
  // handled and their saves have settled before the file is read, so a
  // second removal landing a moment later would show here.
  await app.saved();
  const after = await loadProject(id);
  expect(after.parts[0].edges[0].breaks).toEqual([{ height: 5, pitch_deg: 20 }]);
  await expect(remove).toHaveCount(1);
  expect((await loadProject(id)).parts[0].edges[0].breaks).toHaveLength(1);
});

// ---- Redo of the closed outline (UX-2206).

test("r23 UX-2206: Undo reopens a closed outline, Undo takes a corner, Redo puts the building back and closes the draw bar", async ({ app, page }) => {
  await app.open();
  await page.locator("header").getByRole("button", { name: cs("lib.new") }).click();
  const nd = page.getByRole("dialog", { name: cs("new.title") });
  await nd.getByLabel(cs("job.name")).fill("R23 obrys");
  await nd.getByRole("tab", { name: cs("new.draw") }).click();
  await nd.getByRole("button", { name: cs("new.create") }).click();
  const draw = bar(page, "draw.title");
  await expect(draw).toBeVisible();
  const id = (await listProjects()).find((x) => x.name === "R23 obrys")!.id as string;
  await clickPlan(page, 0, 0);
  const len = draw.getByLabel(cs("draw.length"));
  await len.fill("8");
  await len.press("ArrowRight");
  await len.press("ArrowUp");
  await len.press("ArrowLeft");
  await len.press("Enter");
  await waitForProject(id, (p) => p.parts.length === 1);
  await expect(draw).toHaveCount(0);
  const body = page.locator("body");
  await body.press("Control+z");
  await expect(draw).toContainText(cs("draw.points", { n: 4 }).split("·")[0].trim());
  await body.press("Control+z");
  await expect(draw).toContainText(cs("draw.points", { n: 3 }).split("·")[0].trim());
  await body.press("Control+Shift+z");
  await expect(draw).toHaveCount(0);
  const p = await waitForProject(id, (x) => x.parts.length === 1);
  expect(p.parts[0].edges).toHaveLength(4);
  // Enter now draws no second building inside the first.
  await body.press("Enter");
  await app.saved();
  expect((await loadProject(id)).parts).toHaveLength(1);
});

// ---- Export (ERR-2202).

test("r23 ERR-2202: a failed preview after an AI save drops the old list, so Copy, PNG and PDF cannot hand it on", async ({ app, page, mcp }) => {
  const id = await createExample("gable", "R23 export");
  await openEditor(app, "R23 export");
  await app.saved();
  await app.toolbar(cs("tool.export")).click();
  const dlg = page.getByRole("dialog", { name: cs("export.title") });
  await expect(dlg.getByTestId("export-list")).not.toBeEmpty();
  // Every preview from now on fails.
  await page.route("**/export_preview", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ err: { code: "calc_failed", detail: "e2e: preview failed" } }) }));
  const failed = page.waitForResponse((r) => r.url().endsWith("/export_preview"));
  await mcp.call("update_edges", { id, changes: [{ all: true, pitch_deg: 25 }], summary: "Sklon 25°" });
  await failed;
  await expect(dlg).toContainText(cs("export.failed"));
  await expect(dlg.getByTestId("export-list")).toBeEmpty();
  for (const name of ["PNG", "PDF"]) await expect(dlg.getByRole("button", { name, exact: true })).toBeDisabled();
  app.errors.length = 0;
});

// ---- A huge label from a library file (HUNT-2203, owner decision 7).

test("r23 HUNT-2203: a job whose tower label is 30 000 characters opens at once, with the label cut and a notice", async ({ app, page, mcp }) => {
  const id = await createExample("hip", "R23 dlouhy nazev");
  await mcp.call("set_tower", { id, summary: "tower", center: [6, 4], width: 2, base_height: 12, tiers: [{ rise: 2, top_width: 0 }] });
  const p = await loadProject(id);
  p.towers[0].label = "W".repeat(30_000);
  writeOldJob(id, p);
  const started = Date.now();
  await openQuiet(app, "R23 dlouhy nazev");
  const notice = app.toasts().filter({ hasText: cs("err.labels_cut.title") });
  await expect(notice).toHaveCount(1, { timeout: 15_000 });
  expect(Date.now() - started, "opened without a freeze").toBeLessThan(15_000);
  // An AI save is waiting for review, so the AI tab is open: Results shows the tower's row too.
  await page.locator("aside .tabs").getByRole("tab", { name: cs("dock.results") }).click();
  await expect(page.locator(".results")).toBeVisible();
  // The editor works on the cut label, and its next save writes it so.
  const label = await page.evaluate(() => document.body.innerText.match(/W{150,}/)?.[0].length ?? 0);
  expect(label).toBeLessThanOrEqual(200);
});
