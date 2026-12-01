// Towers and curved walls (ADR 0009).
//
// Edge-cases class 2 for the new operations (review TEST-004, moved here
// from the review board's spec): after a tower placed with the tool, its
// undo, redo, edit and delete, an AI set_tower, an apse, a bent wall and a
// rounded corner, the shown area equals the core's result of the saved file
// and the roof lines follow. MCP parity of the tower dialog and set_tower.
// Then the guards of the review's dialog findings: a refused typed value
// keeps the dialog open (ERR-003), arrows in an object's menu leave it where
// it is (UI-001), a double click on "remove tier" removes one (UI-004), and
// a tower the core does not calculate can be selected (UI-002).
import type { Page } from "@playwright/test";
import { bridge, createExample, expect, loadProject, noToast, test, waitForProject, type App } from "../support/fixtures";
import { bar, firstArea, plan, planMap, planXY, selectWall, setField, shownArea, tool, openEditor } from "../support/editor";
import { hold } from "../support/review";
import { cs } from "../support/i18n";

const job = (example: string, name: string) => createExample(example, name);
const open = (app: App, name: string) => openEditor(app, name);
const core = async (id: string) => await bridge<any>("calc", { project: await loadProject(id) });
async function matchesCore(page: Page, id: string, what: string) {
  await expect.poll(async () => Math.abs((await shownArea(page)) - (await core(id)).totals.roof_area), { message: what, timeout: 10000 }).toBeLessThan(0.01);
}
// The status bar's roof area is on screen whatever dock tab is open (an AI save reopens the AI tab).
async function barArea(page: Page): Promise<number> {
  const text = (await page.locator(".statusbar").textContent()) ?? "";
  const m = text.match(/Plocha střechy:\s*([\d\s,.]+)\s*m²/);
  return m ? Number(m[1].replace(/\s/g, "").replace(",", ".")) : NaN;
}
async function barMatchesCore(page: Page, id: string, what: string) {
  await expect.poll(async () => Math.abs((await barArea(page)) - (await core(id)).totals.roof_area), { message: what, timeout: 10000 }).toBeLessThan(0.01);
}
const lines = (page: Page) => page.locator(".roofline").evaluateAll((ls) => ls.map((l) => [l.getAttribute("x1"), l.getAttribute("y1"), l.getAttribute("x2"), l.getAttribute("y2")].join(",")).sort().join(";"));
/**
 * The roof lines as `lines`, but independent of the plan's zoom and pan:
 * every end point relative to the drawing's lower-left corner, divided by
 * its width, to 1e-4. An arc edit refits the plan when the new arc leaves
 * the pane (audit r3 UX-007), so the screen coordinates of the same roof
 * differ before and after; any change of a line other than one zoom and
 * pan of the whole drawing still changes this string.
 */
const shape = (page: Page) =>
  page.locator(".roofline").evaluateAll((ls) => {
    const seg = ls.map((l) => ["x1", "y1", "x2", "y2"].map((a) => Number(l.getAttribute(a))));
    const xs = seg.flatMap((s) => [s[0], s[2]]);
    const ys = seg.flatMap((s) => [s[1], s[3]]);
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity;
    for (const x of xs) (x0 = Math.min(x0, x)), (x1 = Math.max(x1, x));
    for (const y of ys) y0 = Math.min(y0, y);
    const w = x1 - x0 || 1;
    const r = (v: number) => (Math.round(v * 1e4) / 1e4).toFixed(4);
    return seg.map((s) => [r((s[0] - x0) / w), r((s[1] - y0) / w), r((s[2] - x0) / w), r((s[3] - y0) / w)].join(",")).sort().join(";");
  });

test("C2-a: a tower placed with the tool, undone, redone and deleted", async ({ app, page }) => {
  const id = await job("hip", "E2E vez");
  await open(app, "E2E vez");
  const a0 = await firstArea(page);
  await tool(page, "tool.tower").click();
  const at = await planXY(page, 6, 4);
  await page.mouse.click(at.x, at.y);
  const dlg = page.getByRole("dialog", { name: cs("tower.dialogNew") });
  await expect(dlg).toBeVisible();
  await page.getByTestId("tower-ok").click();
  await expect(dlg).toBeHidden();
  await waitForProject(id, (p) => (p.towers ?? []).length === 1);
  await matchesCore(page, id, "after tower add");
  const a1 = await shownArea(page);
  expect(Math.abs(a1 - a0), "the tower changes the area").toBeGreaterThan(0.01);
  await tool(page, "editor.undo").click();
  await waitForProject(id, (p) => (p.towers ?? []).length === 0);
  await matchesCore(page, id, "after undo");
  expect(await shownArea(page)).toBeCloseTo(a0, 2);
  await tool(page, "editor.redo").click();
  await waitForProject(id, (p) => (p.towers ?? []).length === 1);
  await matchesCore(page, id, "after redo");
  expect(await shownArea(page)).toBeCloseTo(a1, 2);
  // Select the tower in the plan, edit its width in the dialog.
  const c = await planXY(page, 6, 4);
  await page.mouse.click(c.x, c.y);
  const tbar = page.getByTestId("tower-bar");
  await expect(tbar).toBeVisible();
  await tbar.getByRole("button", { name: cs("tower.edit") }).click();
  const dlg2 = page.getByRole("dialog");
  const width = dlg2.getByLabel(cs("tower.width")).first();
  await width.fill("4");
  await width.press("Tab");
  await page.getByTestId("tower-ok").click();
  await waitForProject(id, (p) => p.towers?.[0]?.width === 4);
  await matchesCore(page, id, "after tower edit");
  expect(Math.abs((await shownArea(page)) - a1)).toBeGreaterThan(0.01);
  // Delete with the bar's button.
  await expect(tbar).toBeVisible();
  await tbar.getByRole("button", { name: cs("tower.delete") }).click();
  await waitForProject(id, (p) => (p.towers ?? []).length === 0);
  await matchesCore(page, id, "after tower delete");
  expect(await shownArea(page)).toBeCloseTo(a0, 2);
});

test("C2-b: an AI set_tower save and its change shows the new roof", async ({ app, page, mcp }) => {
  const id = await job("hip", "E2E vez AI");
  await open(app, "E2E vez AI");
  await firstArea(page);
  const a0 = await barArea(page);
  {
    const r = await (mcp as any).tryCall("set_tower", { id, summary: "probe", preset: "onion", center: [6, 4], width: 2, base_height: 12 });
    expect(r.isError, r.text).toBe(false);
    await waitForProject(id, (p) => (p.towers ?? []).length === 1);
    await expect(page.locator(".review")).toBeVisible({ timeout: 15000 });
    await page.getByRole("tab", { name: cs("dock.results") }).click();
    await barMatchesCore(page, id, "after AI set_tower");
    expect(Math.abs((await barArea(page)) - a0)).toBeGreaterThan(0.01);
    const a1 = await barArea(page);
    const r2 = await (mcp as any).tryCall("set_tower", { id, summary: "probe 2", index: 0, width: 3 });
    expect(r2.isError, r2.text).toBe(false);
    await waitForProject(id, (p) => p.towers?.[0]?.width === 3);
    await page.getByRole("tab", { name: cs("dock.results") }).click();
    await barMatchesCore(page, id, "after AI tower change");
    expect(Math.abs((await barArea(page)) - a1)).toBeGreaterThan(0.01);
    const r3 = await (mcp as any).tryCall("delete_items", { id, summary: "probe 3", items: [{ kind: "tower", index: 0 }] });
    expect(r3.isError, r3.text).toBe(false);
    await waitForProject(id, (p) => (p.towers ?? []).length === 0);
    await page.getByRole("tab", { name: cs("dock.results") }).click();
    await barMatchesCore(page, id, "after AI tower delete");
    expect(await barArea(page)).toBeCloseTo(a0, 2);
  }
});

test("C2-c: an apse, a bent wall and a rounded corner from the wall menu", async ({ app, page }) => {
  const id = await job("hip", "E2E oblouk");
  await open(app, "E2E oblouk");
  await firstArea(page);
  const p0 = await loadProject(id);
  const n0 = p0.parts[0].edges.length;
  const l0 = await shape(page);
  const hit = (i: number) => page.locator(".view .wrap > svg g.edge line.hit").nth(i);
  // Apse on wall 2 (index 1).
  await hit(1).click({ button: "right", force: true });
  await page.getByRole("menuitem", { name: cs("arc.apse") }).click();
  const p1 = await waitForProject(id, (p) => p.parts[0].edges.length > n0);
  await matchesCore(page, id, "after apse");
  await expect.poll(() => shape(page)).not.toBe(l0);
  const l1 = await shape(page);
  // Undo, redo.
  await tool(page, "editor.undo").click();
  await waitForProject(id, (p) => p.parts[0].edges.length === n0);
  await matchesCore(page, id, "after undo of apse");
  await expect.poll(() => shape(page)).toBe(l0);
  await tool(page, "editor.redo").click();
  await waitForProject(id, (p) => p.parts[0].edges.length === p1.parts[0].edges.length);
  await matchesCore(page, id, "after redo of apse");
  await expect.poll(() => shape(page)).toBe(l1);
  // Bend wall 1 (index 0) through the dialog.
  await hit(0).click({ button: "right", force: true });
  await page.getByRole("menuitem", { name: cs("arc.bend") }).click();
  await expect(page.getByTestId("arc-ok")).toBeVisible();
  await page.getByTestId("arc-ok").click();
  const n1 = p1.parts[0].edges.length;
  await waitForProject(id, (p) => p.parts[0].edges.length > n1);
  await matchesCore(page, id, "after bend");
  await expect.poll(() => shape(page)).not.toBe(l1);
});

test("C2-d: a rounded corner from the corner menu", async ({ app, page }) => {
  const id = await job("gable", "E2E roh");
  await open(app, "E2E roh");
  await firstArea(page);
  const p0 = await loadProject(id);
  const n0 = p0.parts[0].edges.length;
  const v = p0.parts[0].edges[2].start;
  const l0 = await lines(page);
  const at = await planXY(page, v.x, v.y);
  await page.mouse.click(at.x, at.y, { button: "right" });
  await page.getByRole("menuitem", { name: cs("arc.round") }).click();
  await expect(page.getByTestId("arc-ok")).toBeVisible();
  await page.getByTestId("arc-ok").click();
  await waitForProject(id, (p) => p.parts[0].edges.length > n0);
  await matchesCore(page, id, "after round corner");
  await expect.poll(() => lines(page)).not.toBe(l0);
});

test("PAR-a: a tower from the tool and the same tower over MCP give the same file and result", async ({ app, page, mcp }) => {
  const a = await job("hip", "E2E par UI");
  const b = await job("hip", "E2E par MCP");
  await open(app, "E2E par UI");
  await firstArea(page);
  await tool(page, "tool.tower").click();
  const at = await planXY(page, 6, 4);
  await page.mouse.click(at.x, at.y);
  await page.getByTestId("tower-preset-baroque").click();
  await expect.poll(async () => page.getByRole("dialog").locator("input").count()).toBeGreaterThan(20);
  await page.getByTestId("tower-ok").click();
  const pa = await waitForProject(a, (p) => (p.towers ?? []).length === 1);
  const t = pa.towers[0];
  const r = await (mcp as any).tryCall("set_tower", { id: b, summary: "parity", preset: "baroque", center: [t.center.x, t.center.y], width: t.width, base_height: t.base_height });
  expect(r.isError, r.text).toBe(false);
  const pb = await waitForProject(b, (p) => (p.towers ?? []).length === 1);
  expect(pb.towers).toEqual(pa.towers);
  expect((await core(b)).totals).toEqual((await core(a)).totals);
});

test("ERR-003: a width typed out of range keeps the tower dialog open with the reason, and stores nothing", async ({ app, page }) => {
  const id = await job("hip", "E2E vez typed");
  await open(app, "E2E vez typed");
  await firstArea(page);
  await tool(page, "tool.tower").click();
  const at = await planXY(page, 6, 4);
  await page.mouse.click(at.x, at.y);
  const dlg = page.getByRole("dialog", { name: cs("tower.dialogNew") });
  await expect(dlg).toBeVisible();
  const width = dlg.getByLabel(cs("tower.width")).first();
  await width.fill("500");
  await expect(width).toHaveAttribute("aria-invalid", "true");
  // The real mouse on OK, the focus still in the field (as in WebKit).
  const ok = page.getByTestId("tower-ok");
  const box = (await ok.boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(page.getByTestId("tower-ok-blocked")).toContainText(cs("tower.width"));
  await expect(dlg).toBeVisible();
  expect((await loadProject(id)).towers ?? []).toHaveLength(0);
  // A width it takes: OK stores that one.
  await width.fill("2,5");
  await expect(page.getByTestId("tower-ok-blocked")).toBeHidden();
  await ok.click();
  const p = await waitForProject(id, (x) => (x.towers ?? []).length === 1);
  expect(p.towers[0].width).toBe(2.5);
});

test("UI-001: arrow keys in a tower's menu walk the menu and leave the tower where it is", async ({ app, page, mcp }) => {
  const id = await job("hip", "E2E vez menu");
  await open(app, "E2E vez menu");
  await firstArea(page);
  const r = await (mcp as any).tryCall("set_tower", { id, summary: "a turret for the menu test", preset: "pyramid", center: [6, 4], width: 2, base_height: 12 });
  expect(r.isError, r.text).toBe(false);
  const before = (await waitForProject(id, (p) => (p.towers ?? []).length === 1)).towers[0].center;
  // The editor took the AI's save in: the tower is in the plan.
  await expect(page.getByTestId("plan-tower")).toHaveCount(1);
  await barMatchesCore(page, id, "after the AI's tower");
  const at = await planXY(page, 6, 4);
  await page.mouse.click(at.x, at.y, { button: "right" });
  const menu = page.getByRole("menu");
  await expect(menu).toBeVisible();
  for (let i = 0; i < 3; i++) await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await barMatchesCore(page, id, "after the menu closed");
  expect((await loadProject(id)).towers[0].center).toEqual(before);
});

test("UI-004 / UI-003: a double click on remove tier removes one tier, and the focus stays in the table", async ({ app, page }) => {
  await job("hip", "E2E vez pasy");
  await open(app, "E2E vez pasy");
  await firstArea(page);
  await tool(page, "tool.tower").click();
  const at = await planXY(page, 6, 4);
  await page.mouse.click(at.x, at.y);
  const dlg = page.getByRole("dialog", { name: cs("tower.dialogNew") });
  await page.getByTestId("tower-preset-baroque").click();
  const rows = dlg.getByTestId("tower-tier");
  await expect(rows).toHaveCount(7);
  await dlg.getByRole("button", { name: cs("tower.removeTier", { n: 4 }) }).dblclick();
  await expect(rows).toHaveCount(6);
  // Moving a tier by keyboard keeps the focus on a button of the table.
  await dlg.getByRole("button", { name: cs("tower.tierUp", { n: 2 }) }).focus();
  await page.keyboard.press("Enter");
  await expect.poll(() => page.evaluate(() => document.activeElement?.closest("[data-testid=tower-tier]")?.getAttribute("data-tier"))).toBe("2");
});

test("UI-002: a tower the core does not calculate can be selected and deleted in the plan", async ({ app, page }) => {
  const id = await job("hip", "E2E vez chybna");
  const p = await loadProject(id);
  p.towers = [{ label: "", center: { x: 6, y: 4 }, width: 2, base_height: 12, tiers: [{ rise: 1, top_width: 0, bulge: 5 }] }];
  await bridge("save_project", { id, project: p });
  await open(app, "E2E vez chybna");
  await firstArea(page);
  const at = await planXY(page, 6.3, 4.3);
  await page.mouse.click(at.x, at.y);
  const tbar = page.getByTestId("tower-bar");
  await expect(tbar).toBeVisible();
  await tbar.getByRole("button", { name: cs("tower.delete") }).click();
  await waitForProject(id, (x) => (x.towers ?? []).length === 0);
  await matchesCore(page, id, "after the bad tower was deleted");
});

// ---- Round 2 of the towers audit -----------------------------------------

/** Opens the new-tower dialog at (6, 4) of the open hip job. */
async function newTowerDialog(page: Page) {
  await tool(page, "tool.tower").click();
  const at = await planXY(page, 6, 4);
  await page.mouse.click(at.x, at.y);
  const dlg = page.getByRole("dialog", { name: cs("tower.dialogNew") });
  await expect(dlg).toBeVisible();
  return dlg;
}

/** A press beside every field, on the dialog's own preview caption (a real mouse press, as the user leaves a field). */
async function pressBeside(page: Page) {
  const box = (await page.getByRole("dialog").locator("figcaption").boundingBox())!;
  await page.mouse.click(box.x + 4, box.y + box.height / 2);
}

test("ERR-001: 3000 typed key by key for a 3 m width leaves 3 m, not 30 m, and OK stores 3 m", async ({ app, page }) => {
  const id = await job("hip", "E2E vez 3000");
  await open(app, "E2E vez 3000");
  await firstArea(page);
  const dlg = await newTowerDialog(page);
  const width = dlg.getByLabel(cs("tower.width")).first();
  await expect(width).toHaveValue("3");
  await width.click();
  await width.press("Control+a");
  await page.keyboard.type("3000");
  await expect(width).toHaveAttribute("aria-invalid", "true");
  // While the text is refused, OK is blocked with the reason.
  await expect(page.getByTestId("tower-ok")).toBeDisabled();
  await expect(page.getByTestId("tower-ok-blocked")).toContainText(cs("tower.width"));
  await pressBeside(page);
  // The field shows the value from before the typing, not the prefix "30".
  await expect(width).toHaveValue("3");
  await expect(page.getByTestId("tower-ok-blocked")).toBeHidden({ timeout: 6000 });
  await page.getByTestId("tower-ok").click();
  const p = await waitForProject(id, (x) => (x.towers ?? []).length === 1);
  expect(p.towers[0].width).toBe(3);
});

test("ERR-001: Escape after 250 typed into a tier's rise puts back the rise from before the typing", async ({ app, page }) => {
  const id = await job("hip", "E2E vez esc");
  await open(app, "E2E vez esc");
  await firstArea(page);
  const dlg = await newTowerDialog(page);
  const rise = dlg.getByLabel(`${cs("tower.tierN", { n: 1 })}: ${cs("tower.rise")}`);
  const before = await rise.inputValue();
  await rise.click();
  await rise.press("Control+a");
  await page.keyboard.type("250");
  await expect(rise).toHaveAttribute("aria-invalid", "true");
  await rise.press("Escape");
  await expect(rise).toHaveValue(before);
  await expect(dlg).toBeVisible();
  await page.getByTestId("tower-ok").click();
  const p = await waitForProject(id, (x) => (x.towers ?? []).length === 1);
  expect(String(p.towers[0].tiers[0].rise).replace(".", ",")).toBe(before);
});

test("ERR-001: 100 walls typed for an arc (at most 64) makes no 10-wall arc", async ({ app, page }) => {
  const id = await job("hip", "E2E oblouk 100");
  await open(app, "E2E oblouk 100");
  await firstArea(page);
  const n0 = (await loadProject(id)).parts[0].edges.length;
  await page.locator(".view .wrap > svg g.edge line.hit").nth(0).click({ button: "right", force: true });
  await page.getByRole("menuitem", { name: cs("arc.bend") }).click();
  const seg = page.getByRole("dialog").getByPlaceholder(cs("arc.segmentsAuto"));
  await seg.click();
  await page.keyboard.type("100");
  await expect(seg).toHaveAttribute("aria-invalid", "true");
  await pressBeside2(page);
  // Back to "automatic" (empty), as before the typing.
  await expect(seg).toHaveValue("");
  await expect(seg).not.toHaveAttribute("aria-invalid", "true", { timeout: 6000 });
  await page.getByTestId("arc-ok").click();
  const p = await waitForProject(id, (x) => x.parts[0].edges.length > n0);
  expect(p.parts[0].edges.length - n0 + 1).not.toBe(10);
});
async function pressBeside2(page: Page) {
  const box = (await page.getByRole("dialog").locator(".hint").first().boundingBox())!;
  await page.mouse.click(box.x + 2, box.y + box.height / 2);
}

test("ERR-004: a preset the tower limits refuse is a note in the dialog, not a failed-calculation toast", async ({ app, page }) => {
  await job("hip", "E2E vez predloha");
  await open(app, "E2E vez predloha");
  await firstArea(page);
  const dlg = await newTowerDialog(page);
  const width = dlg.getByLabel(cs("tower.width")).first();
  await width.fill("70");
  await width.press("Tab");
  await page.getByTestId("tower-preset-octagon").click();
  await expect(page.getByTestId("tower-preset-refused")).toBeVisible();
  await noToast(app.toasts().filter({ hasText: cs("err.action.calc") }), 1500, "a failed-calculation toast");
  await expect(dlg).toBeVisible();
});

test("UX-004: a double click on the roof bar's semicircular end makes one apse and no error note", async ({ app, page }) => {
  const id = await job("hip", "E2E apsida dvojklik");
  await open(app, "E2E apsida dvojklik");
  await firstArea(page);
  const n0 = (await loadProject(id)).parts[0].edges.length;
  await selectWall(page, 1);
  const btn = page.getByTestId("def-arcs").getByRole("button", { name: cs("arc.apse") });
  await btn.scrollIntoViewIfNeeded();
  const box = (await btn.boundingBox())!;
  await page.mouse.dblclick(box.x + box.width / 2, box.y + box.height / 2);
  const p = await waitForProject(id, (x) => x.parts[0].edges.length > n0);
  await noToast(app.toasts(), 2000, "a toast after the double click");
  await matchesCore(page, id, "after the apse");
  expect((await loadProject(id)).parts[0].edges.length).toBe(p.parts[0].edges.length);
});

test("UX-003: deleting a building names its tower in the question and deletes the tower with it", async ({ app, page, mcp }) => {
  const id = await job("hip", "E2E vez s budovou");
  // A second building beside, so the delete is not Clear.
  {
    const p = await loadProject(id);
    const other = JSON.parse(JSON.stringify(p.parts[0]));
    for (const e of other.edges) e.start.x += 30;
    other.name = "Budova 2";
    p.parts.push(other);
    await bridge("save_project", { id, project: p });
  }
  await open(app, "E2E vez s budovou");
  await firstArea(page);
  const r = await (mcp as any).tryCall("set_tower", { id, summary: "a turret on building 1", preset: "pyramid", center: [6, 4], width: 2, base_height: 12, label: "Sanktusník" });
  expect(r.isError, r.text).toBe(false);
  await waitForProject(id, (p) => (p.towers ?? []).length === 1);
  await expect(page.getByTestId("plan-tower")).toHaveCount(1);
  await barMatchesCore(page, id, "after the AI's tower");
  await selectWall(page, 0);
  await app.answerConfirm(true);
  await page.getByRole("button", { name: cs("tool.deletePart") }).first().click();
  await waitForProject(id, (p) => p.parts.length === 1);
  const asked = (await app.dialogs()).filter((d) => d.kind === "confirm").map((d) => d.message);
  expect(asked.at(-1)).toContain("Sanktusník");
  expect((await loadProject(id)).towers ?? []).toHaveLength(0);
  await barMatchesCore(page, id, "after the building and its tower were deleted");
});

test("UX-011: Cancel and Escape ask before dropping a typed name, and keep the dialog on No", async ({ app, page }) => {
  await job("hip", "E2E vez zavrit");
  await open(app, "E2E vez zavrit");
  await firstArea(page);
  const dlg = await newTowerDialog(page);
  await dlg.getByLabel(cs("tower.label")).fill("Lucerna");
  await app.answerConfirm(false);
  await dlg.getByRole("button", { name: cs("common.cancel") }).click();
  await expect.poll(async () => (await app.dialogs()).filter((d) => d.kind === "confirm").length).toBe(1);
  await expect(dlg).toBeVisible();
  await app.answerConfirm(true);
  await page.keyboard.press("Escape");
  await expect(dlg).toBeHidden();
  expect((await app.dialogs()).filter((d) => d.kind === "confirm").map((d) => d.message)).toEqual([cs("tower.confirmDiscard"), cs("tower.confirmDiscard")]);
});

test("UX-011: a dialog closed without a change asks nothing", async ({ app, page }) => {
  await job("hip", "E2E vez bez zmeny");
  await open(app, "E2E vez bez zmeny");
  await firstArea(page);
  const dlg = await newTowerDialog(page);
  await dlg.getByRole("button", { name: cs("common.cancel") }).click();
  await expect(dlg).toBeHidden();
  expect((await app.dialogs()).filter((d) => d.kind === "confirm")).toEqual([]);
});

test("UX-002 / UX-008: a tower roof below the roof is a warning on the Results tab; the breakdown lists the shaft's cladding", async ({ app, page, mcp }) => {
  const id = await job("hip", "E2E vez pod strechou");
  await open(app, "E2E vez pod strechou");
  await firstArea(page);
  const r = await (mcp as any).tryCall("set_tower", { id, summary: "a tower sunk into the roof", preset: "pyramid", center: [6, 4], width: 2, base_height: 4, label: "Nízká" });
  expect(r.isError, r.text).toBe(false);
  await waitForProject(id, (p) => (p.towers ?? []).length === 1);
  await expect(page.getByTestId("plan-tower")).toHaveCount(1);
  await barMatchesCore(page, id, "after the AI's tower");
  await page.getByRole("tab", { name: cs("dock.results") }).click();
  await expect(page.getByTestId("results-warned")).toBeVisible();
  await expect(page.getByTestId("res-tower-below")).toBeVisible();
  await expect(page.locator(".results .warn")).toContainText("Nízká");
  // A tower standing out of the roof: no warning, and its cladding is in the breakdown.
  const r2 = await (mcp as any).tryCall("set_tower", { id, summary: "raise it", index: 0, base_height: 12 });
  expect(r2.isError, r2.text).toBe(false);
  await waitForProject(id, (p) => p.towers?.[0]?.base_height === 12);
  await page.getByRole("tab", { name: cs("dock.results") }).click();
  await expect(page.getByTestId("res-tower-below")).toHaveCount(0);
  await page.getByRole("tab", { name: cs("dock.breakdown") }).click();
  await expect(page.getByTestId("bd-tower-shaft")).toBeVisible();
});

test("UX-007: an apse is straightened again from the roof bar, and a bend of an arc wall changes the arc", async ({ app, page }) => {
  const id = await job("hip", "E2E narovnat oblouk");
  await open(app, "E2E narovnat oblouk");
  await firstArea(page);
  const p0 = await loadProject(id);
  const n0 = p0.parts[0].edges.length;
  await selectWall(page, 1);
  // A straight wall of the hip roof is no arc: no button.
  await expect(page.getByTestId("def-arcs")).toBeVisible();
  await expect(page.getByTestId("arc-straighten")).toHaveCount(0);
  await page.getByTestId("def-arcs").getByRole("button", { name: cs("arc.apse") }).click();
  const p1 = await waitForProject(id, (x) => x.parts[0].edges.length > n0);
  // The bar now shows a wall of the arc: it can be changed, then straightened.
  await selectWall(page, 3);
  await page.getByTestId("def-arcs").getByRole("button", { name: cs("arc.bend") }).click();
  await expect(page.getByTestId("arc-ok")).toBeVisible();
  const value = page.getByTestId("arc-value");
  await value.fill("1");
  await page.getByTestId("arc-ok").click();
  await waitForProject(id, (x) => x.parts[0].edges.length > n0 && x.parts[0].edges.length < p1.parts[0].edges.length);
  await matchesCore(page, id, "after the arc was changed");
  await selectWall(page, 3);
  await expect(page.getByTestId("arc-straighten")).toBeVisible();
  await page.getByTestId("arc-straighten").click();
  const p2 = await waitForProject(id, (x) => x.parts[0].edges.length === n0);
  for (const [i, e] of p2.parts[0].edges.entries()) {
    expect(e.start.x, `corner ${i}`).toBeCloseTo(p0.parts[0].edges[i].start.x, 3);
    expect(e.start.y, `corner ${i}`).toBeCloseTo(p0.parts[0].edges[i].start.y, 3);
  }
  await noToast(app.toasts(), 1000, "a toast after straightening");
  await matchesCore(page, id, "after straightening");
});

test("UX-010: a tier's pitch typed in the tower dialog sets its rise", async ({ app, page }) => {
  await job("hip", "E2E sklon pasu");
  await open(app, "E2E sklon pasu");
  await firstArea(page);
  const dlg = await newTowerDialog(page);
  const tiers = dlg.getByTestId("tower-tier");
  const first = tiers.last();
  const pitch = first.getByTestId("tower-tier-pitch");
  await expect(pitch).toBeVisible();
  // Width 3 to a point at 45°: the rise is half the width.
  const top = first.getByLabel(`${cs("tower.tierN", { n: 1 })}: ${cs("tower.topWidth")}`);
  await top.fill("0");
  await top.press("Enter");
  await pitch.fill("45");
  await pitch.press("Enter");
  const rise = first.getByLabel(`${cs("tower.tierN", { n: 1 })}: ${cs("tower.rise")}`);
  await expect(rise).toHaveValue("1,5");
  await expect(pitch).toHaveValue("45");
});

// ---- Audit round 3 (towers-r3-2f87935): the editor's fixes and the review's class 2 probes ----

/** A hip job open in the editor with one AI tower on it (MCP set_tower), accepted. */
async function withTower(app: App, page: Page, mcp: any, name: string, tower: Record<string, unknown> = {}) {
  const id = await job("hip", name);
  await open(app, name);
  await firstArea(page);
  const r = await mcp.tryCall("set_tower", { id, summary: "a turret", preset: "pyramid", center: [6, 4], width: 2, base_height: 12, ...tower });
  expect(r.isError, r.text).toBe(false);
  await waitForProject(id, (p) => (p.towers ?? []).length === 1);
  await expect(page.getByTestId("plan-tower")).toHaveCount(1);
  await bridge("accept_changes", { id }).catch(() => {});
  await barMatchesCore(page, id, "after the AI's tower");
  return id;
}

/** Selects the tower at (x, y) and opens its dialog from the tower bar. */
async function editTowerAt(page: Page, x: number, y: number) {
  const c = await planXY(page, x, y);
  await page.mouse.click(c.x, c.y);
  const tbar = page.getByTestId("tower-bar");
  await expect(tbar).toBeVisible();
  await tbar.getByRole("button", { name: cs("tower.edit") }).click();
  const dlg = page.getByRole("dialog");
  await expect(dlg.getByTestId("tower-tier").first()).toBeVisible();
  return dlg;
}

const row = (page: Page, i: number) => page.getByRole("dialog").locator(`[data-testid=tower-tier][data-tier="${i}"]`);
const riseOf = (page: Page, i: number) => row(page, i).getByLabel(`${cs("tower.tierN", { n: i + 1 })}: ${cs("tower.rise")}`);

test("R3 UX-001 / TEST-001: the building height typed with a tower on the building raises the tower and recalculates", async ({ app, page, mcp }) => {
  const id = await withTower(app, page, mcp, "R3 vez vyska");
  const p0 = await loadProject(id);
  const h0 = p0.towers[0].base_height;
  const a0 = await barArea(page);
  await selectWall(page, 0);
  const height = bar(page, "def.title").getByTestId("building-height");
  await expect(height).toBeVisible();
  const before = Number((await height.inputValue()).replace(",", "."));
  await height.click();
  await height.press("ControlOrMeta+a");
  await page.keyboard.type(String(before + 2).replace(".", ","));
  await height.press("Enter");
  const p1 = await waitForProject(id, (p) => Math.abs(p.towers[0].base_height - (h0 + 2)) < 1e-6, 15000);
  expect(p1.parts[0].edges[0].eave_height).toBeGreaterThan(p0.parts[0].edges[0].eave_height + 1.9);
  await barMatchesCore(page, id, "after the height");
  // Everything rose by 2 m: the area is the same, the tower's base proves it moved.
  expect(Math.abs((await barArea(page)) - a0)).toBeLessThan(0.02);
  await tool(page, "editor.undo").click();
  await waitForProject(id, (p) => Math.abs(p.towers[0].base_height - h0) < 1e-6);
  await barMatchesCore(page, id, "after undo of the height");
});

test("R3 UX-001: a building height that would put a tower's eave below the ground is refused with the tower's name", async ({ app, page, mcp }) => {
  // A 45° tier with a 1 m overhang: its eave lies 1 m under the tower roof's start.
  const id = await withTower(app, page, mcp, "R3 vez vyska odmitnuta", { preset: undefined, tiers: [{ rise: 1, top_width: 0 }], overhang: 1, base_height: 2, label: "Sanktusník" });
  const p0 = await loadProject(id);
  await selectWall(page, 0);
  const height = bar(page, "def.title").getByTestId("building-height");
  const before = Number((await height.inputValue()).replace(",", "."));
  await height.click();
  await height.press("ControlOrMeta+a");
  await page.keyboard.type(String(before - 2.5).replace(".", ","));
  await height.press("Enter");
  const toast = app.toasts().filter({ hasText: "Sanktusník" });
  await expect(toast).toBeVisible();
  await expect(toast).toContainText(cs("prob.tower_overhangWhy.ground", { z: "−1" }));
  await expect(height).toHaveValue(String(before).replace(".", ","));
  const p1 = await loadProject(id);
  expect(p1.towers[0].base_height).toBe(p0.towers[0].base_height);
  expect(p1.parts[0].edges[0].eave_height).toBe(p0.parts[0].edges[0].eave_height);
});

/** A tower of two tiers (1 m wide at 1 m, then a point at 3 m) with its dialog open and `tower_tier_rise` held. */
async function heldPitch(app: App, page: Page, mcp: any, name: string, tiers = [{ rise: 1, top_width: 1 }, { rise: 2, top_width: 0 }]) {
  const id = await withTower(app, page, mcp, name, { preset: undefined, tiers, label: "Hold" });
  await editTowerAt(page, 6, 4);
  const rise = await hold(page, "item_geometry", (b) => b?.request?.op === "tower_tier_rise");
  return { id, rise };
}

async function typePitch(page: Page, tier: number, v: string) {
  const f = row(page, tier).getByTestId("tower-tier-pitch");
  await f.fill(v);
  await f.press("Enter");
}

test("R3 ERR-001: a pitch whose rise comes back after its tier was moved is dropped with a note", async ({ app, page, mcp }) => {
  const { id, rise } = await heldPitch(app, page, mcp, "R3 sklon presun");
  await typePitch(page, 1, "45");
  await expect.poll(() => rise.held()).toBe(1);
  await row(page, 1).locator("button[data-act=down]").click();
  rise.release();
  await expect(page.getByTestId("tower-field-note")).toContainText(cs("tower.pitchStale"));
  // The moved tier keeps its rise of 2 m, the other its 1 m.
  await expect(riseOf(page, 0)).toHaveValue("2");
  await expect(riseOf(page, 1)).toHaveValue("1");
  await page.getByTestId("tower-ok").click();
  const p = await waitForProject(id, (x) => x.towers[0].tiers[0].rise === 2);
  expect(p.towers[0].tiers.map((t: any) => [t.rise, t.top_width])).toEqual([[2, 0], [1, 1]]);
});

test("R3 ERR-001: a pitch whose rise comes back after a tier was removed or added is dropped", async ({ app, page, mcp }) => {
  const { id, rise } = await heldPitch(app, page, mcp, "R3 sklon odebrat", [{ rise: 1, top_width: 1.5 }, { rise: 1, top_width: 1 }, { rise: 2, top_width: 0 }]);
  await typePitch(page, 1, "45");
  await expect.poll(() => rise.held()).toBe(1);
  await row(page, 0).locator("button[data-act=remove]").click();
  rise.release();
  await expect(page.getByTestId("tower-field-note")).toContainText(cs("tower.pitchStale"));
  // What was tier 3 keeps its 2 m.
  await expect(riseOf(page, 1)).toHaveValue("2");
  await expect(riseOf(page, 0)).toHaveValue("1");
  // Add a tier with a pitch out: the same (a new hold; the last route registered answers first).
  const rise2 = await hold(page, "item_geometry", (b) => b?.request?.op === "tower_tier_rise");
  await typePitch(page, 0, "60");
  await expect.poll(() => rise2.held()).toBe(1);
  await page.getByRole("dialog").getByRole("button", { name: cs("tower.addTier") }).click();
  rise2.release();
  await expect(page.getByTestId("tower-field-note")).toContainText(cs("tower.pitchStale"));
  await expect(riseOf(page, 0)).toHaveValue("1");
  await page.getByTestId("tower-ok").click();
  const p = await waitForProject(id, (x) => x.towers[0].tiers.length === 3);
  expect(p.towers[0].tiers[0].rise).toBe(1);
});

test("R3 ERR-001: a pitch whose rise comes back after the shaft's width was typed is dropped", async ({ app, page, mcp }) => {
  const { id, rise } = await heldPitch(app, page, mcp, "R3 sklon sirka");
  await typePitch(page, 0, "50");
  await expect.poll(() => rise.held()).toBe(1);
  const facts = await page.getByTestId("tower-facts").textContent();
  const width = page.getByRole("dialog").getByLabel(cs("tower.width")).first();
  await width.fill("3");
  await width.press("Tab");
  // The preview of the wider tower is in before the old rise comes back.
  await expect(page.getByTestId("tower-facts")).not.toHaveText(facts ?? "");
  rise.release();
  await expect(page.getByTestId("tower-field-note")).toContainText(cs("tower.pitchStale"));
  await expect(riseOf(page, 0)).toHaveValue("1");
  await page.getByTestId("tower-ok").click();
  const p = await waitForProject(id, (x) => x.towers[0].width === 3);
  expect(p.towers[0].tiers[0].rise).toBe(1);
});

test("R3 ERR-002 / UX-003: a refused pitch is a note, OK stays usable, and the mark goes when the rise is typed", async ({ app, page, mcp }) => {
  const id = await withTower(app, page, mcp, "R3 sklon odmitnut", { preset: undefined, tiers: [{ rise: 1, top_width: 0 }] });
  await editTowerAt(page, 6, 4);
  await typePitch(page, 0, "95");
  const note = page.getByTestId("tower-field-note");
  await expect(note).toContainText(cs("tower.pitchNarrows"));
  const pitch = row(page, 0).getByTestId("tower-tier-pitch");
  await expect(pitch).toHaveAttribute("aria-invalid", "true");
  await expect(pitch).toHaveValue("45");
  await expect(page.getByTestId("tower-ok-blocked")).toHaveCount(0);
  // The roofer does what it says: another rise. The pitch field shows the new, valid pitch, unmarked.
  await riseOf(page, 0).fill("1,5");
  await riseOf(page, 0).press("Tab");
  await expect(pitch).not.toHaveAttribute("aria-invalid", "true");
  await expect(note).toHaveCount(0);
  await page.getByTestId("tower-ok").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await waitForProject(id, (x) => x.towers[0].tiers[0].rise === 1.5);
});

test("R3 ERR-003: Ctrl+D on a tower at 50 towers says the tower limit and the roof stays calculated", async ({ app, page }) => {
  const id = await job("hip", "R3 padesat vezi");
  {
    const p = await loadProject(id);
    const t = (await bridge<any>("tower_preset", { kind: "pyramid", center: { x: 1, y: 1 }, width: 0.5, baseHeight: 12 })) as any;
    p.towers = Array.from({ length: 50 }, (_, k) => ({ ...t, center: { x: 1 + (k % 10), y: 1 + Math.floor(k / 10) * 1.4 } }));
    await bridge("save_project", { id, project: p });
  }
  await open(app, "R3 padesat vezi");
  await firstArea(page);
  const a0 = await barArea(page);
  const c = await planXY(page, 1, 1);
  await page.mouse.click(c.x, c.y);
  await expect(page.getByTestId("tower-bar")).toBeVisible();
  await page.keyboard.press("Control+d");
  const lim = cs("prob.tower_limit");
  await expect(app.toasts().filter({ hasText: lim.charAt(0).toUpperCase() + lim.slice(1, 20) })).toBeVisible();
  await noToast(app.toasts().filter({ hasText: cs("err.action.calc") }), 1500, "a failed-calculation toast");
  expect((await loadProject(id)).towers).toHaveLength(50);
  expect(await barArea(page)).toBeCloseTo(a0, 2);
});

test("R3 ARCH-003: Delete building names exactly the towers the core removes (not one that also stands on another building)", async ({ app, page }) => {
  const id = await job("hip", "R3 kridlo");
  {
    const p = await loadProject(id);
    const wing = JSON.parse(JSON.stringify(p.parts[0]));
    for (const e of wing.edges) e.start.x += 8;
    wing.name = "Wing";
    p.parts.push(wing);
    const t = (await bridge<any>("tower_preset", { kind: "pyramid", center: { x: 0, y: 0 }, width: 1, baseHeight: 12 })) as any;
    p.towers = [
      { ...t, center: { x: 10, y: 4 }, label: "in both" },
      { ...t, center: { x: 17, y: 4 }, label: "wing only" },
      { ...t, center: { x: 2, y: 4 }, label: "main only" },
    ];
    await bridge("save_project", { id, project: p });
  }
  await open(app, "R3 kridlo");
  await firstArea(page);
  await selectWall(page, 4, 1);
  await app.answerConfirm(true);
  await page.getByRole("button", { name: cs("tool.deletePart") }).first().click();
  const p = await waitForProject(id, (x) => x.parts.length === 1);
  const asked = (await app.dialogs()).filter((d) => d.kind === "confirm").map((d) => d.message);
  expect(asked).toHaveLength(1);
  expect(asked[0]).toContain("wing only");
  expect(asked[0]).not.toContain("in both");
  expect(p.towers.map((t: any) => t.label).sort()).toEqual(["in both", "main only"]);
});

test("R3 UI-010: Delete building on the only building keeps and does not take unasked a tower beside it", async ({ app, page }) => {
  const id = await job("hip", "R3 vez mimo");
  {
    const p = await loadProject(id);
    const t = (await bridge<any>("tower_preset", { kind: "pyramid", center: { x: 0, y: 0 }, width: 1, baseHeight: 12 })) as any;
    p.towers = [{ ...t, center: { x: 6, y: 4 }, label: "Na budově" }, { ...t, center: { x: 30, y: 4 }, label: "Mimo" }];
    await bridge("save_project", { id, project: p });
  }
  await open(app, "R3 vez mimo");
  await firstArea(page);
  await selectWall(page, 0);
  await app.answerConfirm(true);
  await page.getByRole("button", { name: cs("tool.deletePart") }).first().click();
  const p = await waitForProject(id, (x) => x.parts.length === 0);
  const asked = (await app.dialogs()).filter((d) => d.kind === "confirm").map((d) => d.message);
  expect(asked).toHaveLength(1);
  expect(asked[0]).toContain("Na budově");
  expect(asked[0]).not.toBe(cs("editor.confirmClear"));
  expect(p.towers.map((t: any) => t.label)).toEqual(["Mimo"]);
});

test("R3 UX-004 / UX-005: a rounded corner's radius is changed and the rounding removed from the bar's arc menu", async ({ app, page }) => {
  const id = await job("hip", "R3 zaobleni");
  // Corner 2 rounded with a 2.5 m radius before the job is opened.
  const corner = (await loadProject(id)).parts[0].edges[1].start;
  {
    const p = await loadProject(id);
    await bridge("save_project", { id, project: await bridge<any>("arc_edit", { project: p, part: 0, edit: { op: "round_corner", index: 1, radius: 2.5, segments: 6 } }) });
  }
  await open(app, "R3 zaobleni");
  await firstArea(page);
  const p0 = await loadProject(id);
  await selectWall(page, 2);
  // The arc menu sits beside More, in view at 1360x860.
  const btn = page.getByTestId("def-arc-menu");
  const box = (await btn.boundingBox())!;
  expect(box.x + box.width).toBeLessThanOrEqual(1360);
  await btn.click();
  await expect(page.getByRole("menuitem", { name: cs("arc.straighten") })).toHaveCount(0);
  await page.getByRole("menuitem", { name: cs("arc.changeRadius") }).click();
  const value = page.getByTestId("arc-value");
  await expect(value).toHaveValue("2,5");
  await value.fill("1,5");
  await page.getByTestId("arc-ok").click();
  const p1 = await waitForProject(id, (x) => JSON.stringify(x.parts[0].edges) !== JSON.stringify(p0.parts[0].edges), 10000);
  const run = await bridge<any>("item_geometry", { request: { op: "arc_run", part: p1.parts[0], edge: 2 } });
  expect(run.radius).toBeCloseTo(1.5, 2);
  await matchesCore(page, id, "after the radius");
  await selectWall(page, 2);
  await page.getByTestId("def-arc-menu").click();
  await page.getByRole("menuitem", { name: cs("arc.unround") }).click();
  const p2 = await waitForProject(id, (x) => x.parts[0].edges.length === 4);
  expect(p2.parts[0].edges[1].start.x).toBeCloseTo(corner.x, 3);
  expect(p2.parts[0].edges[1].start.y).toBeCloseTo(corner.y, 3);
  await matchesCore(page, id, "after the rounding was removed");
});

test("R3 UI-005: the wall menu offers no Straighten on a straight wall", async ({ app, page }) => {
  await job("hip", "R3 menu rovna");
  await open(app, "R3 menu rovna");
  await firstArea(page);
  await page.locator(".view .wrap > svg g.edge line.hit").nth(0).click({ button: "right", force: true });
  await expect(page.getByRole("menuitem", { name: cs("arc.bend") })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: cs("arc.straighten") })).toHaveCount(0);
});

test("R3 UX-007: an apse from the wall menu stays in the plan pane", async ({ app, page }) => {
  const id = await job("hip", "R3 apsida v pohledu");
  await open(app, "R3 apsida v pohledu");
  await firstArea(page);
  const hit = (i: number) => page.locator(".view .wrap > svg g.edge line.hit").nth(i);
  await hit(1).click({ button: "right", force: true });
  await page.getByRole("menuitem", { name: cs("arc.apse") }).click();
  await waitForProject(id, (x) => x.parts[0].edges.length > 4);
  await expect
    .poll(async () => {
      // The pane box and the job read on every try: the plan refits after the
      // apse, and a box taken once before that is stale (round 22 E811).
      // One calibration per try (two cursor reads), not two per corner, so
      // a try fits the poll on a loaded machine (r23 E811B); the corners
      // outside are named, so a failure shows where they are.
      const pane = (await plan(page).boundingBox())!;
      const p = await loadProject(id);
      const toPage = await planMap(page);
      const out: string[] = [];
      for (const e of p.parts[0].edges) {
        const c = toPage(e.start.x, e.start.y);
        if (c.x < pane.x || c.x > pane.x + pane.width || c.y < pane.y || c.y > pane.y + pane.height) {
          out.push(`(${e.start.x}, ${e.start.y}) at page (${c.x.toFixed(0)}, ${c.y.toFixed(0)}) outside pane ${pane.x.toFixed(0)},${pane.y.toFixed(0)} ${pane.width.toFixed(0)}x${pane.height.toFixed(0)}`);
        }
      }
      return out;
    }, { message: "corners outside the plan pane", timeout: 20_000 })
    .toEqual([]);
});

test("R3 UX-002 / UX-008: a round tower with an overhang shows its shaft in the plan; Postup names each tier's list row", async ({ app, page, mcp }) => {
  await withTower(app, page, mcp, "R3 rotunda", { preset: undefined, tiers: [{ rise: 1.5, top_width: 0 }], shape: "circle", width: 3, overhang: 0.5 });
  await expect(page.getByTestId("plan-tower-shaft")).toHaveCount(1);
  await page.getByRole("tab", { name: cs("dock.breakdown") }).click();
  await expect(page.getByTestId("bd-tower-list-row").first()).toContainText(cs("bd.listRow", { row: "" }).trim());
});

// The review's class 2 probes of round 3 (TEST-013): the tower's keys, drag,
// overhang, a standard roof replacing its building and a copy of its building
// recalculate.

test("R3 TEST-013: arrow keys, Ctrl+D and Delete on a selected tower recalculate", async ({ app, page, mcp }) => {
  const id = await withTower(app, page, mcp, "R3 vez klavesy", { center: [3, 2] });
  const c = await planXY(page, 3, 2);
  await page.mouse.click(c.x, c.y);
  await expect(page.getByTestId("tower-bar")).toBeVisible();
  const l0 = await lines(page);
  for (let i = 0; i < 4; i++) await page.keyboard.press("Shift+ArrowRight");
  const p1 = await waitForProject(id, (p) => Math.abs(p.towers[0].center.x - 5) < 1e-6);
  expect(p1.towers[0].center.y).toBeCloseTo(2, 6);
  await barMatchesCore(page, id, "after the nudge");
  await expect.poll(() => lines(page), { message: "the roof lines follow the shaft" }).not.toBe(l0);
  await page.keyboard.press("Control+d");
  await waitForProject(id, (p) => (p.towers ?? []).length === 2);
  await expect(page.getByTestId("plan-tower")).toHaveCount(2);
  await barMatchesCore(page, id, "after the copy");
  await app.answerConfirm(true);
  await page.keyboard.press("Delete");
  await waitForProject(id, (p) => (p.towers ?? []).length === 1);
  await expect(page.getByTestId("plan-tower")).toHaveCount(1);
  await barMatchesCore(page, id, "after Delete");
  await tool(page, "editor.undo").click();
  await waitForProject(id, (p) => (p.towers ?? []).length === 2);
  await barMatchesCore(page, id, "after undo of Delete");
});

test("R3 TEST-013: a tower dragged in the plan recalculates at the drop", async ({ app, page, mcp }) => {
  const id = await withTower(app, page, mcp, "R3 vez tah", { center: [3, 2] });
  // The drawing as `shape` (to 1e-4): with More open the plan fits at a
  // scale like 20.78 px/m, where the same roof drawn again differs in the
  // 14th digit of a pixel (PR #64).
  const l0 = await shape(page);
  const a = await planXY(page, 3, 2);
  const b = await planXY(page, 8, 5);
  await page.mouse.move(a.x, a.y);
  await page.mouse.down();
  await page.mouse.move((a.x + b.x) / 2, (a.y + b.y) / 2, { steps: 5 });
  await page.mouse.move(b.x, b.y, { steps: 5 });
  await page.mouse.up();
  const p = await waitForProject(id, (x) => Math.hypot(x.towers[0].center.x - 3, x.towers[0].center.y - 2) > 1);
  expect(Math.hypot(p.towers[0].center.x - 8, p.towers[0].center.y - 5)).toBeLessThan(0.3);
  await barMatchesCore(page, id, "after the drag");
  await expect.poll(() => shape(page)).not.toBe(l0);
  await tool(page, "editor.undo").click();
  await waitForProject(id, (x) => Math.hypot(x.towers[0].center.x - 3, x.towers[0].center.y - 2) < 1e-6);
  await barMatchesCore(page, id, "after undo of the drag");
  await expect.poll(() => shape(page)).toBe(l0);
});

test("R3 TEST-013: an overhang typed in the tower dialog is stored and the area follows", async ({ app, page, mcp }) => {
  const id = await withTower(app, page, mcp, "R3 vez presah");
  const a0 = await barArea(page);
  const dlg = await editTowerAt(page, 6, 4);
  const over = dlg.getByLabel(cs("tower.overhang"));
  await over.fill("0,4");
  await over.press("Tab");
  await page.getByTestId("tower-ok").click();
  await waitForProject(id, (p) => p.towers?.[0]?.overhang === 0.4);
  await barMatchesCore(page, id, "after the overhang");
  expect((await barArea(page)) - a0, "the roof grew by the overhang").toBeGreaterThan(0.5);
});

test("R3 TEST-013: a standard roof replacing a building names its tower, deletes it and recalculates", async ({ app, page, mcp }) => {
  const id = await withTower(app, page, mcp, "R3 vez nahradit", { center: [11, 7] });
  await selectWall(page, 0);
  await tool(page, "tool.standard").click();
  const dlg = page.getByRole("dialog", { name: cs("std.title") });
  await expect(dlg).toBeVisible();
  await dlg.getByRole("radio", { name: cs("std.replace") }).click().catch(() => {});
  const fields = dlg.locator("input[type=text]");
  await setField(fields.nth(0), 6);
  await setField(fields.nth(1), 5);
  await app.answerConfirm(true);
  await dlg.getByRole("button", { name: cs("common.ok") }).click();
  const p = await waitForProject(id, (x) => (x.towers ?? []).length === 0, 15000);
  expect(p.parts.length).toBe(1);
  const asked = (await app.dialogs()).filter((d: any) => d.kind === "confirm").map((d: any) => d.message);
  expect(asked.length, JSON.stringify(asked)).toBe(1);
  await barMatchesCore(page, id, "after the replacement");
  await expect(page.getByTestId("plan-tower")).toHaveCount(0);
});

test("R3 TEST-013: a building copied with the transform dialog carries its tower, and both towers are in the figures", async ({ app, page, mcp }) => {
  const id = await withTower(app, page, mcp, "R3 vez kopie");
  const a0 = await barArea(page);
  await selectWall(page, 0);
  await tool(page, "tool.transform").click();
  const dlg = page.getByRole("dialog", { name: cs("xf.title") });
  await setField(dlg.getByLabel(cs("xf.dx")), 30);
  await setField(dlg.getByLabel(cs("xf.copies")), 1);
  await dlg.getByRole("button", { name: cs("common.ok") }).click();
  const p = await waitForProject(id, (x) => x.parts.length === 2, 15000);
  expect((p.towers ?? []).length, "the copy has its tower").toBe(2);
  expect(Math.abs(p.towers[1].center.x - p.towers[0].center.x)).toBeCloseTo(30, 3);
  await barMatchesCore(page, id, "after the copy");
  await expect(page.getByTestId("plan-tower")).toHaveCount(2);
  expect((await barArea(page)) / a0).toBeCloseTo(2, 2);
});

// Audit round 22 TEST-2108 V17: a rectangular tower's second pitch is listed
// in Results with the area the core gives its depth sides.
test("r22 V17: Results lists a rectangular tower's depth sides with the core's area", async ({ app, page, mcp }) => {
  const id = await withTower(app, page, mcp, "R22 obdelnikova vez", { shape: "rectangle", width: 2, depth: 3, tiers: [{ rise: 2, top_width: 0 }] });
  const c = await core(id);
  const depth = c.towers?.[0]?.result?.tiers?.[0]?.depth_sides;
  expect(depth?.area, JSON.stringify(c.towers?.[0]?.result?.tiers?.[0])).toBeGreaterThan(0);
  await page.getByRole("tab", { name: cs("dock.results") }).click();
  const row = page.getByTestId("res-tower-depth");
  await expect(row).toHaveCount(1);
  const shown = new Intl.NumberFormat("cs-CZ", { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(depth.area);
  await expect(row.locator("td.v")).toHaveText(`${shown} m²`);
});

// Audit round 24 ERR-2301: Edit building, a building drag and Duplicate that
// carry a tower over another building's chimney are refused like the save
// refuses them: the dialog stays open with the reason beside OK, the drag
// goes back, and the file and the plan keep the job as it was.
async function towerBesideChimney(app: App, page: Page, mcp: any, name: string) {
  const id = await job("gable", name);
  await open(app, name);
  await firstArea(page);
  await mcp.call("transform_part", { id, summary: "copy", op: "move", dx: 16, dy: 0, copies: 1 });
  await mcp.call("add_object", { id, summary: "chimney", kind: "chimney", x: 19.3, y: 4.3, width: 0.6, depth: 0.6 });
  await mcp.call("set_tower", { id, summary: "tower", center: [6, 4], width: 2, preset: "pyramid", base_height: 5 });
  await waitForProject(id, (p) => (p.towers ?? []).length === 1);
  await expect(page.getByTestId("plan-tower")).toHaveCount(1);
  await bridge("accept_changes", { id }).catch(() => {});
  await barMatchesCore(page, id, "the job as made");
  return id;
}

test("r24 ERR-2301: Edit building that moves a tower over another building's chimney is refused beside OK and changes nothing", async ({ app, page, mcp }) => {
  const id = await towerBesideChimney(app, page, mcp, "R24 vez posun");
  const before = await loadProject(id);
  const a0 = await barArea(page);
  await selectWall(page, 0);
  await tool(page, "tool.transform").click();
  const dlg = page.getByRole("dialog", { name: cs("xf.title") });
  await setField(dlg.getByLabel(cs("xf.dx")), 13);
  await dlg.getByRole("button", { name: cs("common.ok") }).click();
  const why = dlg.getByTestId("xform-refused");
  await expect(why).toBeVisible();
  await expect(why).toContainText(cs("tower.over.chimney"));
  await expect(dlg).toBeVisible();
  // A changed move clears the old reason.
  await setField(dlg.getByLabel(cs("xf.dx")), 0.5);
  await expect(why).toHaveCount(0);
  await dlg.getByRole("button", { name: cs("common.cancel") }).click();
  await expect(dlg).toHaveCount(0);
  await app.saved();
  expect((await loadProject(id)).parts).toEqual(before.parts);
  expect((await loadProject(id)).towers).toEqual(before.towers);
  expect(await barArea(page)).toBeCloseTo(a0, 2);
  expect(app.errors).toEqual([]);
});

test("r24 ERR-2301: a building dragged with its tower over another building's chimney goes back with the reason", async ({ app, page, mcp }) => {
  const id = await towerBesideChimney(app, page, mcp, "R24 vez tah");
  const before = await loadProject(id);
  const a0 = await barArea(page);
  const map = await planMap(page);
  // On the ridge of building 1, away from its tower (6, 4).
  const at = map(2.5, 4);
  await page.mouse.click(at.x, at.y);
  await expect(page.locator("path.fill.movable")).toHaveCount(1);
  const to = map(15.5, 4);
  await page.mouse.move(at.x, at.y);
  await page.mouse.down();
  for (let i = 1; i <= 10; i++) await page.mouse.move(at.x + ((to.x - at.x) * i) / 10, at.y);
  await page.mouse.up();
  const toast = page.locator(".toast", { hasText: cs("tower.over.chimney") });
  await expect(toast).toBeVisible();
  await expect.poll(() => barArea(page)).toBeCloseTo(a0, 2);
  await app.saved();
  expect((await loadProject(id)).parts).toEqual(before.parts);
  expect(app.errors).toEqual([]);
});
