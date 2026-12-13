// Drawing footprints: clicks in the plan, typed lengths with the arrow
// buttons and keys, undo point, cancel, close, presets and the Insert key.
import { clickPlan, openEditor, planMap, planXY, selectWall, setField, shownArea, tool } from "./editor";
import { createExample, expect, listProjects, loadProject, test, waitForProject } from "./fixtures";
import { cs } from "./i18n";

async function newDrawnJob(app: import("./fixtures").App, prefs?: Record<string, unknown>) {
  const page = app.page;
  await app.open(prefs ? { prefs } : {});
  await page.locator("header").getByRole("button", { name: cs("lib.new") }).click();
  const dlg = page.getByRole("dialog", { name: cs("new.title") });
  await dlg.getByLabel(cs("job.name")).fill("Kreslená");
  await dlg.getByRole("tab", { name: cs("new.draw") }).click();
  await dlg.getByRole("button", { name: cs("new.create") }).click();
  const draw = page.getByRole("toolbar", { name: cs("draw.title") });
  await expect(draw).toBeVisible();
  return { draw, id: (await listProjects())[0].id as string };
}

test.describe("drawing a footprint", () => {
  test("first corner by click, walls by length + arrow keys, Enter closes", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await expect(draw).toContainText(cs("draw.start"));
    await expect(draw.getByRole("button", { name: cs("draw.close") })).toBeDisabled();
    await clickPlan(page, 2, 2);
    await expect(draw).toContainText(cs("draw.points", { n: 1 }));
    const len = draw.getByLabel(cs("draw.length"));
    await len.fill("10");
    await len.press("ArrowRight");
    await len.fill("6,5");
    await len.press("ArrowUp");
    await len.fill("10");
    await len.press("ArrowLeft");
    await expect(draw).toContainText(cs("draw.points", { n: 4 }));
    await len.press("Enter");
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges.map((e: any) => e.start)).toEqual([
      { x: 2, y: 2 },
      { x: 12, y: 2 },
      { x: 12, y: 8.5 },
      { x: 2, y: 8.5 },
    ]);
    expect(p.parts[0].name).toBe(cs("editor.mainPart"));
    await expect.poll(() => shownArea(page)).toBeGreaterThan(65);
  });

  test("lengths typed on the plan go into the length field; the next length replaces the last (UX-001 r1)", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 2, 2);
    // The real keyboard, with the focus where the click left it (not fill()).
    await page.keyboard.type("10,5");
    await page.keyboard.press("ArrowRight");
    await page.keyboard.type("8");
    await page.keyboard.press("ArrowUp");
    await page.keyboard.type("10,5");
    await page.keyboard.press("ArrowLeft");
    await expect(draw).toContainText(cs("draw.points", { n: 4 }));
    await page.keyboard.press("Enter");
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges.map((e: any) => e.start)).toEqual([
      { x: 2, y: 2 },
      { x: 12.5, y: 2 },
      { x: 12.5, y: 10 },
      { x: 2, y: 10 },
    ]);
  });

  test("typed in the length field, the next length replaces the last after each wall (UX-001 r1)", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    const len = draw.getByLabel(cs("draw.length"));
    await len.click();
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("10,5");
    await page.keyboard.press("ArrowRight");
    await expect(len).toBeFocused();
    await page.keyboard.type("8");
    await expect(len).toHaveValue("8");
    await page.keyboard.press("ArrowUp");
    await expect(draw).toContainText(cs("draw.points", { n: 3 }));
    await page.keyboard.type("10,5");
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("Enter");
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges.map((e: any) => e.start)).toEqual([
      { x: 0, y: 0 },
      { x: 10.5, y: 0 },
      { x: 10.5, y: 8 },
      { x: 0, y: 8 },
    ]);
  });

  test("arrow buttons in all eight directions, undo point, close with the button", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    const len = draw.getByLabel(cs("draw.length"));
    const arrows = draw.locator(".arrows button");
    await expect(arrows).toHaveCount(8);
    await len.fill("4");
    await arrows.nth(2).click(); // →
    await arrows.nth(5).click(); // ↗
    await arrows.nth(1).click(); // ↑
    await arrows.nth(4).click(); // ↖
    await arrows.nth(0).click(); // ←
    await arrows.nth(6).click(); // ↙
    await arrows.nth(3).click(); // ↓
    await expect(draw).toContainText(cs("draw.points", { n: 8 }));
    await draw.getByRole("button", { name: cs("draw.undo") }).click();
    await expect(draw).toContainText(cs("draw.points", { n: 7 }));
    await draw.getByRole("button", { name: cs("draw.close") }).click();
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges).toHaveLength(7);
    const s = Math.SQRT1_2 * 4;
    expect(p.parts[0].edges[2].start.x).toBeCloseTo(4 + s, 3);
    expect(p.parts[0].edges[2].start.y).toBeCloseTo(s, 3);
  });

  test("clicking corners and the first corner again closes; Backspace removes a point", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    await clickPlan(page, 8, 0);
    await clickPlan(page, 9, 9);
    await page.keyboard.press("Backspace");
    await expect(draw).toContainText(cs("draw.points", { n: 2 }));
    await clickPlan(page, 8, 6);
    await clickPlan(page, 0, 6);
    await clickPlan(page, 0, 0);
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges.map((e: any) => [e.start.x, e.start.y])).toEqual([
      [0, 0],
      [8, 0],
      [8, 6],
      [0, 6],
    ]);
  });

  test("a double-click on the last corner finishes the building and calculates it (Jakub 2026-11-14)", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    await clickPlan(page, 10, 0);
    await clickPlan(page, 10, 7);
    // The wall that closing will add is shown before closing.
    await expect(page.getByTestId("draft-close")).toBeVisible();
    const at = await planXY(page, 0, 7);
    await page.mouse.dblclick(at.x, at.y);
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges.map((e: any) => [e.start.x, e.start.y])).toEqual([
      [0, 0],
      [10, 0],
      [10, 7],
      [0, 7],
    ]);
    await expect.poll(() => shownArea(page)).toBeGreaterThan(70);
  });

  test("the finish button and Ctrl+I join the last corner to the first", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    await clickPlan(page, 6, 0);
    await clickPlan(page, 6, 5);
    await expect(draw.getByTestId("draw-close")).toHaveText(cs("draw.close"));
    await page.keyboard.press("Control+i");
    await expect(draw).toHaveCount(0);
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.parts[0].edges).toHaveLength(3);
    await expect.poll(() => shownArea(page)).toBeGreaterThan(10);
  });

  test("a footprint drawn clockwise is stored counter-clockwise", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    const len = draw.getByLabel(cs("draw.length"));
    await len.fill("5");
    await len.press("ArrowUp");
    await len.press("ArrowRight");
    await len.press("ArrowDown");
    await len.press("Enter");
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    const pts = p.parts[0].edges.map((e: any) => e.start);
    const area = pts.reduce((s: number, a: any, i: number) => {
      const b = pts[(i + 1) % pts.length];
      return s + a.x * b.y - b.x * a.y;
    }, 0);
    expect(area).toBeGreaterThan(0);
  });

  test("presets set pitch, eave height and overhang of the new walls", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await setField(draw.getByLabel(cs("edge.pitch")), 22);
    await setField(draw.getByLabel(cs("edge.eaveHeight")), 2.75);
    await setField(draw.getByLabel(cs("edge.overhang")), 0.35);
    await clickPlan(page, 0, 0);
    const len = draw.getByLabel(cs("draw.length"));
    await len.fill("6");
    await len.press("ArrowRight");
    await len.press("ArrowUp");
    await len.press("ArrowLeft");
    await len.press("Enter");
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    for (const e of p.parts[0].edges) expect(e).toMatchObject({ pitch_deg: 22, eave_height: 2.75, overhang: 0.35 });
  });

  test("Escape and Cancel stop drawing without adding a part", async ({ app, page }) => {
    const { draw, id } = await newDrawnJob(app);
    await clickPlan(page, 0, 0);
    await clickPlan(page, 5, 0);
    await page.keyboard.press("Escape");
    await expect(draw).toHaveCount(0);
    await tool(page, "tool.draw").click();
    await clickPlan(page, 0, 0);
    await draw.getByRole("button", { name: cs("draw.cancel") }).click();
    await expect(draw).toHaveCount(0);
    await page.waitForTimeout(700);
    expect((await loadProject(id)).parts).toEqual([]);
  });

  test("Walls tool and the Insert key add a second part next to the first", async ({ app, page }) => {
    const id = await createExample("gable", "Sedlo");
    await openEditor(app, "Sedlo");
    await page.locator("body").press("Insert");
    const draw = page.getByRole("toolbar", { name: cs("draw.title") });
    await expect(draw).toBeVisible();
    await clickPlan(page, 13, 1);
    const len = draw.getByLabel(cs("draw.length"));
    await len.fill("4");
    await len.press("ArrowRight");
    await len.press("ArrowUp");
    await len.press("ArrowLeft");
    await len.press("Enter");
    const p = await waitForProject(id, (p) => p.parts.length === 2);
    expect(p.parts[1].name).toBe(cs("editor.partN", { n: 2 }));
    await expect(page.locator(".statusbar")).toContainText(cs("status.walls", { n: 8, p: 2 }));
    await expect(page.locator(".results")).toContainText(cs("res.areas"));
    // Undo removes the whole new part in one step.
    await tool(page, "editor.undo").click();
    await waitForProject(id, (p) => p.parts.length === 1);
  });
});

test.describe("standard roof tool", () => {
  test("replace the selected part, or add a new part beside it", async ({ app, page }) => {
    const id = await createExample("gable", "Sedlo");
    await openEditor(app, "Sedlo");
    // With nothing selected the dialog adds a part; with a wall selected it
    // offers to replace that part.
    await tool(page, "tool.standard").click();
    const dlg = page.getByRole("dialog", { name: cs("std.title") });
    await expect(dlg.getByLabel(cs("std.add"))).toBeChecked();
    await dlg.getByRole("button", { name: cs("common.cancel") }).click();
    await selectWall(page, 0);
    await tool(page, "tool.standard").click();
    await dlg.getByRole("radio", { name: cs("std.hip"), exact: true }).click();
    await setField(dlg.getByLabel(cs("std.length")), 10);
    await setField(dlg.getByLabel(cs("std.width")), 7);
    await expect(dlg.getByLabel(cs("std.replace"))).toBeChecked();
    await dlg.getByRole("button", { name: cs("common.ok") }).click();
    let p = await waitForProject(id, (p) => p.parts[0].edges.every((e: any) => e.pitch_deg !== 90));
    expect(p.parts).toHaveLength(1);
    expect(p.parts[0].edges[1].start).toEqual({ x: 10, y: 0 });

    await tool(page, "tool.standard").click();
    await dlg.getByRole("radio", { name: cs("std.shed"), exact: true }).click();
    await dlg.getByLabel(cs("std.add")).check();
    await dlg.getByRole("button", { name: cs("common.ok") }).click();
    p = await waitForProject(id, (p) => p.parts.length === 2);
    expect(Math.min(...p.parts[1].edges.map((e: any) => e.start.x))).toBe(12);

    await tool(page, "tool.standard").click();
    await dlg.getByRole("button", { name: cs("common.cancel") }).click();
    await expect(dlg).toHaveCount(0);
  });
});

// Review 2026-12-13 r2: the arrow is the bar's main path, so a refused typed
// length says why there as Enter does (UX-101); after walls typed by length,
// Ctrl+Z and Backspace remove the last corner as on the plan (UX-102, owner
// decision 3 of UX-1902), and - / + still zoom the plan.
test.describe("typed walls (review r2)", () => {
  test("a refused length or angle with an arrow key or button shows its reason (UX-101)", async ({ app, page }) => {
    const { draw } = await newDrawnJob(app);
    await clickPlan(page, 2, 2);
    await page.keyboard.type("10");
    await page.keyboard.press("ArrowRight");
    await expect(draw).toContainText(cs("draw.points", { n: 2 }));
    const why = page.getByTestId("num-why");
    await page.keyboard.type("200000");
    await page.keyboard.press("ArrowUp");
    await expect(why).toBeVisible();
    await expect(why).toContainText("0,01");
    await expect(draw).toContainText(cs("draw.points", { n: 2 }));
    const len = draw.getByLabel(cs("draw.length"));
    await len.fill("abc");
    await draw.getByRole("button", { name: cs("draw.dirUp") }).click();
    await expect(why).toHaveText(cs("num.nan"));
    await expect(draw).toContainText(cs("draw.points", { n: 2 }));
    await expect(why).toHaveCount(0, { timeout: 5000 });
    await len.fill("4");
    await draw.getByTestId("draw-angle").fill("999");
    await draw.getByTestId("draw-angle-go").click();
    await expect(why).toBeVisible();
    await expect(draw).toContainText(cs("draw.points", { n: 2 }));
  });

  test("after typed walls, Ctrl+Z and Backspace in the length field remove the last corner (UX-102)", async ({ app, page }) => {
    const { draw } = await newDrawnJob(app);
    await clickPlan(page, 2, 2);
    const len = draw.getByLabel(cs("draw.length"));
    await page.keyboard.type("6");
    await page.keyboard.press("ArrowRight");
    await page.keyboard.type("4");
    await page.keyboard.press("ArrowUp");
    await expect(draw).toContainText(cs("draw.points", { n: 3 }));
    await expect(len).toBeFocused();
    await page.keyboard.press("ControlOrMeta+z");
    await expect(draw).toContainText(cs("draw.points", { n: 2 }));
    // The field keeps the last length, stored as Enter stores it.
    await expect(len).toHaveValue("4,00");
    await page.keyboard.press("Backspace");
    await expect(draw).toContainText(cs("draw.points", { n: 1 }));
    // Edited text: Ctrl+Z is the field's own text undo, no corner goes.
    await page.keyboard.type("6");
    await page.keyboard.press("ArrowRight");
    await expect(draw).toContainText(cs("draw.points", { n: 2 }));
    await page.keyboard.type("5");
    await page.keyboard.press("ControlOrMeta+z");
    await expect(draw).toContainText(cs("draw.points", { n: 2 }));
    // An emptied field: Backspace removes the last corner.
    await len.fill("");
    await len.press("Backspace");
    await expect(draw).toContainText(cs("draw.points", { n: 1 }));
  });

  test("a held Backspace removes one corner, and Backspace after Tab edits the text (code review CODE-001)", async ({ app, page }) => {
    const { draw } = await newDrawnJob(app);
    await clickPlan(page, 2, 2);
    const len = draw.getByLabel(cs("draw.length"));
    for (const [l, k] of [["6", "ArrowRight"], ["4", "ArrowUp"], ["6", "ArrowLeft"]]) {
      await page.keyboard.type(l);
      await page.keyboard.press(k);
    }
    await expect(draw).toContainText(cs("draw.points", { n: 4 }));
    await len.fill("");
    // Held down: the second press is a key repeat.
    await page.keyboard.down("Backspace");
    await page.keyboard.down("Backspace");
    await page.keyboard.up("Backspace");
    await expect(draw).toContainText(cs("draw.points", { n: 3 }));
    // Focus by Tab: the selected text is the user's to edit, no corner goes.
    await page.keyboard.type("5");
    await page.keyboard.press("ArrowDown");
    await expect(draw).toContainText(cs("draw.points", { n: 4 }));
    await page.keyboard.press("Tab");
    await page.keyboard.press("Shift+Tab");
    await expect(len).toBeFocused();
    await page.keyboard.press("Backspace");
    await expect(len).toHaveValue("");
    await expect(draw).toContainText(cs("draw.points", { n: 4 }));
  });

  test("with no plan shown (3D only), - in the length field is the field's own key (code review)", async ({ app }) => {
    const { draw } = await newDrawnJob(app, { layout: "3d" });
    const len = draw.getByLabel(cs("draw.length"));
    await len.click();
    await len.press("End");
    await len.press("-");
    await expect(len).toHaveValue(/-$/);
  });

  test("- and + zoom the plan with the focus in the length field (UX-102)", async ({ app, page }) => {
    const { draw } = await newDrawnJob(app);
    await clickPlan(page, 2, 2);
    const len = draw.getByLabel(cs("draw.length"));
    await page.keyboard.type("6");
    await expect(len).toBeFocused();
    const scale = async () => {
      const m = await planMap(page);
      return m(10, 0).x - m(0, 0).x;
    };
    const s0 = await scale();
    await len.press("-");
    await expect(len).toHaveValue("6");
    await expect.poll(scale).toBeLessThan(s0 * 0.9);
    await len.press("+");
    await expect(len).toHaveValue("6");
    await expect.poll(scale).toBeGreaterThan(s0 * 0.95);
  });
});
