// The editor toolbar after the toolbar check of 2026-12-12: the "By hand"
// menu button that holds the roof line and manual face tools (owner's
// decision, F1), a fresh draft on every switch between them (U1), keys and
// text undo pressed in a dialog act on nothing behind it (U2, U3), the
// transform dialog's OK while a field is refused (U4), and a standard roof
// that replaces a building takes that building's place (U5).
import { bar, clickPlan, manualMenu, manualTool, openEditor, plan, planXY, selectWall, setField, tool } from "./editor";
import { bridge, createExample, expect, loadProject, test, waitForProject } from "./fixtures";
import { cs } from "./i18n";

const menuItem = (page: import("@playwright/test").Page, kind: "line" | "face") =>
  manualMenu(page).getByRole("menuitemcheckbox", { name: cs(`tool.${kind}`), exact: true });

/**
 * Every confirm() waits for the test until `release`: `asked` waits for one
 * open question, `answer(true|false)` gives the user's answer to it.
 */
async function holdConfirms(page: import("@playwright/test").Page) {
  await page.evaluate(() => {
    const w = window as any;
    w.__held = [];
    w.confirm = (m: string) => {
      w.__e2e.dialogs.push({ kind: "confirm", message: String(m) });
      return new Promise((res) => w.__held.push(res));
    };
  });
  return {
    asked: () => expect.poll(() => page.evaluate(() => (window as any).__held.length)).toBe(1),
    answer: (yes: boolean) => page.evaluate((y) => (window as any).__held.shift()(y), yes),
    /** Back to the queued answers of `app.answerConfirm`. */
    release: () =>
      page.evaluate(() => {
        const w = window as any;
        w.confirm = (m: string) => {
          w.__e2e.dialogs.push({ kind: "confirm", message: String(m) });
          return Promise.resolve(w.__e2e.confirm.length ? w.__e2e.confirm.shift() : true);
        };
      }),
  };
}

test.describe("the By hand menu button (owner, 2026-12-12)", () => {
  test("one button with a menu of the roof line and manual face tools, by mouse and keyboard", async ({ app, page }) => {
    await createExample("gable", "Ručně menu");
    await openEditor(app, "Ručně menu");
    const toolbar = page.getByRole("toolbar").first();
    const button = tool(page, "tool.manual");
    await expect(button).toBeEnabled();
    // The two tools are no toolbar buttons of their own any more.
    await expect(toolbar.getByRole("button", { name: cs("tool.line"), exact: true })).toHaveCount(0);
    await expect(toolbar.getByRole("button", { name: cs("tool.face"), exact: true })).toHaveCount(0);
    await expect(button).toHaveAttribute("aria-haspopup", "menu");
    await expect(button).toHaveAttribute("aria-expanded", "false");
    // A menu button is not a toggle button: the menu's entries say which tool is on.
    await expect(button).not.toHaveAttribute("aria-pressed");
    await expect(button).toHaveAttribute("title", cs("tool.manualHint"));

    // Click: the menu opens under the button with both tools, their icons and hints.
    await button.click();
    const menu = manualMenu(page);
    await expect(menu).toBeVisible();
    await expect(button).toHaveAttribute("aria-expanded", "true");
    for (const kind of ["line", "face"] as const) {
      await expect(menuItem(page, kind)).toHaveAttribute("aria-checked", "false");
      await expect(menuItem(page, kind)).toHaveAccessibleDescription(cs(`tool.${kind}Hint`));
      await expect(menuItem(page, kind).locator("svg")).toHaveCount(1);
    }
    const mb = (await menu.boundingBox())!;
    const bb = (await button.boundingBox())!;
    expect(mb.y).toBeGreaterThanOrEqual(bb.y + bb.height);
    // The first entry has the focus; the arrows move (and wrap), Enter picks.
    await expect(menuItem(page, "line")).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(menuItem(page, "face")).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(menuItem(page, "line")).toBeFocused();
    await page.keyboard.press("ArrowUp");
    await expect(menuItem(page, "face")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(menu).toHaveCount(0);
    await expect(button).toHaveAttribute("aria-expanded", "false");
    await expect(button).toHaveClass(/\bon\b/);
    await expect(page.getByTestId("place-bar")).toHaveAttribute("data-kind", "face");
    await expect(button).toBeFocused();

    // Enter on the button opens the menu again; the tool that is on is checked.
    await page.keyboard.press("Enter");
    await expect(menu).toBeVisible();
    await expect(menuItem(page, "face")).toHaveAttribute("aria-checked", "true");
    await expect(menuItem(page, "line")).toHaveAttribute("aria-checked", "false");
    // Escape closes the menu only: the focus is back on the button, the tool stays on.
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
    await expect(button).toBeFocused();
    await expect(button).toHaveClass(/\bon\b/);
    await expect(page.getByTestId("place-bar")).toHaveAttribute("data-kind", "face");

    // Space opens it, and so does ArrowDown.
    await page.keyboard.press("Space");
    await expect(menu).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
    await page.keyboard.press("ArrowDown");
    await expect(menu).toBeVisible();
    await expect(menuItem(page, "line")).toBeFocused();
    // Enter on the roof line: the line tool takes over from the face tool.
    await page.keyboard.press("Enter");
    await expect(page.getByTestId("place-bar")).toHaveAttribute("data-kind", "line");
    await expect(button).toHaveClass(/\bon\b/);

    // A click outside closes the menu and does nothing else.
    await button.click();
    await expect(menu).toBeVisible();
    const hero = (await page.locator(".results .hero").boundingBox())!;
    await page.mouse.click(hero.x + 10, hero.y + 10);
    await expect(menu).toHaveCount(0);
    await expect(page.getByTestId("place-bar")).toHaveAttribute("data-kind", "line");
    // A second click on the button closes the menu it opened.
    await button.click();
    await expect(menu).toBeVisible();
    await button.click();
    await expect(menu).toHaveCount(0);
    // Picking the tool that is on turns it off, as the old button's second press did.
    await manualTool(page, "line");
    await expect(button).not.toHaveClass(/\bon\b/);
    await expect(page.getByTestId("place-bar")).toHaveCount(0);
  });

  test("the menu is whole and usable in the icon-only toolbar at 600x420", async ({ app, page }) => {
    await page.setViewportSize({ width: 600, height: 420 });
    await createExample("gable", "Ručně malé");
    await openEditor(app, "Ručně malé");
    const button = tool(page, "tool.manual");
    // Icon only: the label is hidden, the button is a small square.
    await expect.poll(async () => (await button.boundingBox())!.width).toBeLessThanOrEqual(40);
    await button.click();
    const menu = manualMenu(page);
    await expect(menu).toBeVisible();
    const box = (await menu.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.y).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(600);
    expect(box.y + box.height).toBeLessThanOrEqual(420);
    // Not clipped by the toolbar's sideways scroll, nor covered: each entry is what lies at its centre.
    for (const kind of ["line", "face"] as const) {
      const item = menuItem(page, kind);
      const b = (await item.boundingBox())!;
      const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest('[role="menuitemcheckbox"]')?.textContent ?? null, [b.x + b.width / 2, b.y + b.height / 2]);
      expect(hit, kind).toContain(cs(`tool.${kind}`));
    }
    await menuItem(page, "face").click();
    await expect(menu).toHaveCount(0);
    await expect(page.getByTestId("place-bar")).toHaveAttribute("data-kind", "face");
  });

  test("Tab and Shift+Tab leave the open menu to the toolbar's next and previous control (review UI-002)", async ({ app, page }) => {
    await createExample("gable", "Ručně Tab");
    await openEditor(app, "Ručně Tab");
    const button = tool(page, "tool.manual");
    const menu = manualMenu(page);
    await button.click();
    await expect(menuItem(page, "line")).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(menu).toHaveCount(0);
    await expect(tool(page, "tool.flat")).toBeFocused();
    await button.click();
    await expect(menuItem(page, "line")).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Shift+Tab");
    await expect(menu).toHaveCount(0);
    await expect(tool(page, "tool.tower")).toBeFocused();
    // Nothing was picked on the way out.
    await expect(button).not.toHaveClass(/\bon\b/);
    await expect(page.getByTestId("place-bar")).toHaveCount(0);
  });

  test("the open menu is gone once the result goes and the button is off (review To check)", async ({ app, page }) => {
    const id = await createExample("gable", "Ručně ztráta");
    await openEditor(app, "Ručně ztráta");
    const button = tool(page, "tool.manual");
    await button.click();
    await expect(manualMenu(page)).toBeVisible();
    // An outside save the core cannot calculate: the result goes.
    await page.route(/\/calc$/, (r) =>
      r.fulfill({ contentType: "application/json", headers: { "access-control-allow-origin": "*" }, body: JSON.stringify({ err: { code: "too_complex", detail: "too complex" } }) }),
    );
    const p = await loadProject(id);
    p.parts[0].edges[0].pitch_deg = 25;
    await bridge("save_project", { id, project: p });
    await expect(page.locator(".results").getByTestId("res-calc-failed")).toBeVisible();
    await expect(manualMenu(page)).toHaveCount(0);
    await expect(button).toBeDisabled();
    await expect(page.getByTestId("place-bar")).toHaveCount(0);
    app.errors.length = 0;
  });

  test("the button is off while the job has no calculated result", async ({ app, page }) => {
    await createExample("hip", "Ručně bez výsledku");
    await page.route(/\/calc$/, (r) =>
      r.fulfill({ contentType: "application/json", headers: { "access-control-allow-origin": "*" }, body: JSON.stringify({ err: { code: "too_complex", detail: "too complex" } }) }),
    );
    await openEditor(app, "Ručně bez výsledku");
    await expect(page.locator(".results").getByTestId("res-calc-failed")).toBeVisible();
    await expect(tool(page, "tool.manual")).toBeDisabled();
    app.errors.length = 0;
  });
});

test.describe("toolbar check 2026-12-12", () => {
  test("switching between Manual face and Roof line starts a fresh draft (U1)", async ({ app, page }) => {
    const id = await createExample("gable", "Čerstvý návrh");
    await openEditor(app, "Čerstvý návrh");
    await app.saved();
    const points = page.getByTestId("place-points");
    // Three corners of a face, then the roof line: its first click is its first end, not a line from the face's corner.
    await manualTool(page, "face");
    for (const [x, y] of [[1, 1], [3, 1], [3, 2]]) await clickPlan(page, x, y);
    await expect(points).toHaveText(cs("place.points", { n: 3 }));
    await manualTool(page, "line");
    await expect(points).toHaveText(cs("place.points", { n: 0 }));
    await clickPlan(page, 2, 6);
    await expect(points).toHaveText(cs("place.points", { n: 1 }));
    expect((await loadProject(id)).manual_lines ?? []).toHaveLength(0);
    await clickPlan(page, 5, 6);
    let p = await waitForProject(id, (p) => (p.manual_lines ?? []).length === 1);
    expect(p.manual_lines[0].a.slice(0, 2)).toEqual([2, 6]);
    expect(p.manual_lines[0].b.slice(0, 2)).toEqual([5, 6]);
    // A line's first end, then the face tool: the face has only the corners clicked with it.
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("place-bar")).toHaveCount(0);
    await manualTool(page, "line");
    await clickPlan(page, 10, 6);
    await expect(points).toHaveText(cs("place.points", { n: 1 }));
    await manualTool(page, "face");
    await expect(points).toHaveText(cs("place.points", { n: 0 }));
    for (const [x, y] of [[8, 2], [10, 2], [10, 4]]) await clickPlan(page, x, y);
    await expect(points).toHaveText(cs("place.points", { n: 3 }));
    await page.keyboard.press("Enter");
    p = await waitForProject(id, (p) => (p.manual_faces ?? []).length === 1);
    expect(p.manual_faces[0].points).toEqual([
      { x: 8, y: 2 },
      { x: 10, y: 2 },
      { x: 10, y: 4 },
    ]);
    expect(p.manual_lines).toHaveLength(1);
  });

  test("Enter, Backspace and Escape pressed in a dialog leave the footprint drawn behind it alone (U2)", async ({ app, page }) => {
    const id = await createExample("gable", "Klávesy v dialogu");
    await openEditor(app, "Klávesy v dialogu");
    await app.saved();
    await tool(page, "tool.draw").click();
    const draw = page.getByRole("toolbar", { name: cs("draw.title") });
    await expect(draw).toBeVisible();
    for (const [x, y] of [[2, 2], [6, 2], [6, 5]]) await clickPlan(page, x, y);
    const three = cs("draw.points", { n: 3 });
    await expect(draw).toContainText(three);
    const dlg = page.getByRole("dialog", { name: cs("std.title") });
    const cancel = dlg.getByRole("button", { name: cs("common.cancel") });

    // Enter on the dialog's Cancel: the dialog closes, the footprint is not finished.
    await tool(page, "tool.standard").click();
    await expect(dlg).toBeVisible();
    await cancel.focus();
    await page.keyboard.press("Enter");
    await expect(dlg).toHaveCount(0);
    await expect(draw).toContainText(three);

    // Backspace in the dialog takes no corner, and the Escape that closes it keeps the footprint.
    await tool(page, "tool.standard").click();
    await expect(dlg).toBeVisible();
    await cancel.focus();
    await page.keyboard.press("Backspace");
    await expect(draw).toContainText(three);
    await page.keyboard.press("Escape");
    await expect(dlg).toHaveCount(0);
    await expect(draw).toBeVisible();
    await expect(draw).toContainText(three);
    await app.saved();
    expect((await loadProject(id)).parts).toHaveLength(1);
  });

  test("Ctrl+Z in a dialog changes no field behind it; the dialog's own field keeps its text undo (U3)", async ({ app, page }) => {
    const id = await createExample("gable", "Zpět v dialogu");
    await openEditor(app, "Zpět v dialogu");
    await app.saved();
    await selectWall(page, 0);
    const pitch = bar(page, "def.title").getByLabel(cs("edge.pitch"));
    await pitch.fill("45");
    await pitch.press("Enter");
    await waitForProject(id, (p) => p.parts[0].edges[0].pitch_deg === 45);
    await app.saved();
    for (const [key, title] of [
      ["tool.standard", "std.title"],
      ["tool.transform", "xf.title"],
    ]) {
      await tool(page, key).click();
      const dlg = page.getByRole("dialog", { name: cs(title) });
      await expect(dlg).toBeVisible();
      await dlg.getByRole("button", { name: cs("common.cancel") }).focus();
      await page.keyboard.press("ControlOrMeta+z");
      // The wall bar's field behind the dialog still shows the stored pitch, nothing typed.
      await expect(pitch).toHaveValue("45");
      await expect(pitch).not.toHaveAttribute("data-typing");
      await dlg.getByRole("button", { name: cs("common.cancel") }).click();
      await expect(dlg).toHaveCount(0);
      await expect(pitch).toHaveValue("45");
      await expect(pitch).not.toHaveAttribute("data-typing");
    }
    // In a text field of the dialog, Ctrl+Z still undoes that field's own typing.
    await tool(page, "tool.standard").click();
    const dlg = page.getByRole("dialog", { name: cs("std.title") });
    const length = dlg.getByLabel(cs("std.length"));
    const before = await length.inputValue();
    await length.click();
    await length.press("ControlOrMeta+a");
    await page.keyboard.type("15");
    await expect(length).toHaveValue("15");
    await page.keyboard.press("ControlOrMeta+z");
    await expect(length).toHaveValue(before);
    await expect(pitch).toHaveValue("45");
    await dlg.getByRole("button", { name: cs("common.cancel") }).click();
    await expect(dlg).toHaveCount(0);
    await app.saved();
    expect((await loadProject(id)).parts[0].edges[0].pitch_deg).toBe(45);
  });

  test("the transform dialog's OK is off while any of its fields is refused, in every mode (U4)", async ({ app, page }) => {
    const id = await createExample("gable", "Odmítnuté kopie");
    await openEditor(app, "Odmítnuté kopie");
    await selectWall(page, 0);
    await tool(page, "tool.transform").click();
    const dlg = page.getByRole("dialog", { name: cs("xf.title") });
    const ok = dlg.getByRole("button", { name: cs("common.ok"), exact: true });
    const copies = dlg.getByTestId("xf-copies");
    await setField(dlg.getByLabel(cs("xf.dx")), 15);
    await expect(ok).toBeEnabled();
    // A copy count out of range (the field says so): no move with the last valid count.
    for (const typed of ["120", "-3"]) {
      await copies.fill(typed);
      await expect(copies).toHaveAttribute("aria-invalid", "true");
      await expect(ok).toBeDisabled();
    }
    await copies.fill("2");
    await expect(ok).toBeEnabled();
    // A shift that is no number.
    await dlg.getByLabel(cs("xf.dx")).fill("abc");
    await expect(dlg.getByLabel(cs("xf.dx"))).toHaveAttribute("aria-invalid", "true");
    await expect(ok).toBeDisabled();
    await dlg.getByLabel(cs("xf.dx")).fill("15");
    await expect(ok).toBeEnabled();
    // Rotate: a refused copy count and a refused angle.
    await dlg.getByRole("radio", { name: cs("xf.rotate") }).click();
    await copies.fill("120");
    await expect(ok).toBeDisabled();
    await copies.fill("1");
    await expect(ok).toBeEnabled();
    await dlg.getByLabel(cs("xf.angle")).fill("x");
    await expect(ok).toBeDisabled();
    await dlg.getByLabel(cs("xf.angle")).fill("90");
    await expect(ok).toBeEnabled();
    // Mirror makes one copy at most.
    await dlg.getByRole("radio", { name: cs("xf.mirror") }).click();
    await copies.fill("3");
    await expect(copies).toHaveAttribute("aria-invalid", "true");
    await expect(ok).toBeDisabled();
    await copies.fill("0");
    await expect(ok).toBeEnabled();
    // Parallel wall: a refused distance.
    await dlg.getByRole("radio", { name: cs("xf.wall") }).click();
    await dlg.getByLabel(cs("xf.dist")).fill("abc");
    await expect(ok).toBeDisabled();
    await dlg.getByLabel(cs("xf.dist")).fill("0,5");
    await expect(ok).toBeEnabled();
    await dlg.getByRole("button", { name: cs("common.cancel") }).click();
    await expect(dlg).toHaveCount(0);
    await app.saved();
    const p = await loadProject(id);
    expect(p.parts).toHaveLength(1);
    expect(p.parts[0].edges[0].start).toEqual({ x: 0, y: 0 });
  });

  test("a standard roof that replaces the selected building takes its place (U5)", async ({ app, page }) => {
    const id = await createExample("gable", "Nahradit na místě");
    await openEditor(app, "Nahradit na místě");
    const dlg = page.getByRole("dialog", { name: cs("std.title") });
    // A second building beside the first.
    await tool(page, "tool.standard").click();
    await dlg.getByRole("radio", { name: cs("std.shed"), exact: true }).click();
    await dlg.getByLabel(cs("std.add")).check();
    await dlg.getByRole("button", { name: cs("common.ok") }).click();
    const two = await waitForProject(id, (p) => p.parts.length === 2);
    const min = (part: any, k: "x" | "y") => Math.min(...part.edges.map((e: any) => e.start[k]));
    const place = { x: min(two.parts[1], "x"), y: min(two.parts[1], "y") };
    expect(place.x).toBeGreaterThan(0);
    await expect(plan(page)).toBeVisible();
    // Building 2 selected: a hip roof replaces it where it stood, not at 0,0 over building 1.
    await selectWall(page, 4, 1);
    await tool(page, "tool.standard").click();
    await dlg.getByRole("radio", { name: cs("std.hip"), exact: true }).click();
    await setField(dlg.getByLabel(cs("std.length")), 6);
    await setField(dlg.getByLabel(cs("std.width")), 5);
    await expect(dlg.getByLabel(cs("std.replace"))).toBeChecked();
    await dlg.getByRole("button", { name: cs("common.ok") }).click();
    const size = (part: any) => [Math.max(...part.edges.map((e: any) => e.start.x)) - min(part, "x"), Math.max(...part.edges.map((e: any) => e.start.y)) - min(part, "y")].sort();
    const p = await waitForProject(id, (p) => p.parts.length === 2 && size(p.parts[1]).join() === "5,6");
    expect({ x: min(p.parts[1], "x"), y: min(p.parts[1], "y") }).toEqual(place);
    // Building 1 is untouched.
    expect(p.parts[0].edges.map((e: any) => e.start)).toEqual(two.parts[0].edges.map((e: any) => e.start));
  });
});

test.describe("core fixes in the editor (toolbar check 2026-12-12)", () => {
  const chimney = (x: number, y: number) => ({ corners: [{ x, y }, { x: x + 0.6, y }, { x: x + 0.6, y: y + 0.6 }, { x, y: y + 0.6 }], height: 9 });

  test("Delete building names the chimneys on its roof, removes them with it and keeps the others (U8, core C2)", async ({ app, page }) => {
    const id = await createExample("hip", "Smazat s komíny");
    const p0 = await loadProject(id);
    const copy = structuredClone(p0.parts[0]);
    copy.name = "Garáž";
    for (const e of copy.edges) e.start.x += 15;
    p0.parts.push(copy);
    p0.chimneys = [chimney(4, 3), chimney(19, 3), chimney(21, 4)];
    await bridge("save_project", { id, project: p0 });
    await openEditor(app, "Smazat s komíny");
    await selectWall(page, 4, 1);
    await app.answerConfirm(false);
    await tool(page, "tool.deletePart").click();
    const asked = cs("editor.confirmDeletePartObjects", { name: "Garáž", what: cs("res.obj.chimneys", { n: 2 }) });
    await expect.poll(async () => (await app.dialogs()).at(-1)?.message).toBe(asked);
    expect((await loadProject(id)).parts).toHaveLength(2);
    await app.answerConfirm(true);
    await tool(page, "tool.deletePart").click();
    const p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.chimneys.map((c: any) => c.corners[0])).toEqual([{ x: 4, y: 3 }]);
    expect((await app.dialogs()).filter((d) => d.kind === "confirm").at(-1)?.message).toBe(asked);
  });

  test("Delete building removes the job's only roof opening and only window with it, and Undo brings them back (review ERR-001)", async ({ app, page }) => {
    // The core's answer leaves out a list the delete emptied (the file
    // format skips empty lists): the editor kept the openings it had asked about.
    const id = await createExample("hip", "Smazat s otvorem");
    const p0 = await loadProject(id);
    const copy = structuredClone(p0.parts[0]);
    copy.name = "Garáž";
    for (const e of copy.edges) e.start.x += 15;
    p0.parts.push(copy);
    p0.roof_openings = [{ ...chimney(19, 3), height: 0 }];
    p0.windows = [{ x: 19, y: 1.5, width: 0.78, height: 1.18 }];
    await bridge("save_project", { id, project: p0 });
    await openEditor(app, "Smazat s otvorem");
    await selectWall(page, 4, 1);
    await app.answerConfirm(true);
    await tool(page, "tool.deletePart").click();
    await waitForProject(id, (p) => p.parts.length === 1);
    await app.saved();
    const saved = await loadProject(id);
    expect(saved.roof_openings ?? []).toEqual([]);
    expect(saved.windows ?? []).toEqual([]);
    await page.locator("body").press("ControlOrMeta+z");
    const back = await waitForProject(id, (p) => p.parts.length === 2);
    expect(back.roof_openings).toHaveLength(1);
    expect(back.windows).toHaveLength(1);
  });

  test("Delete building asks again when an outside save puts objects onto the building while the question is open (review ERR-003)", async ({ app, page }) => {
    const id = await createExample("hip", "Smazat při AI");
    const p0 = await loadProject(id);
    const copy = structuredClone(p0.parts[0]);
    copy.name = "Garáž";
    for (const e of copy.edges) e.start.x += 15;
    p0.parts.push(copy);
    p0.chimneys = [chimney(4, 3)];
    await bridge("save_project", { id, project: p0 });
    await openEditor(app, "Smazat při AI");
    await selectWall(page, 4, 1);
    const q = await holdConfirms(page);
    await tool(page, "tool.deletePart").click();
    await q.asked();
    expect((await app.dialogs()).at(-1)?.message).toBe(cs("editor.confirmDeletePart", { name: "Garáž" }));
    // An AI puts two chimneys onto Garáž while the question is open.
    const ai = await loadProject(id);
    ai.chimneys = [chimney(4, 3), chimney(19, 3), chimney(21, 4)];
    await bridge("save_project", { id, project: ai });
    await expect(page.locator("path.opening.chimney")).toHaveCount(3);
    await q.answer(true);
    // Yes to a question that named no chimney: asked again, naming them; nothing deleted yet.
    await q.asked();
    const again = cs("editor.confirmDeletePartObjects", { name: "Garáž", what: cs("res.obj.chimneys", { n: 2 }) });
    expect((await app.dialogs()).at(-1)?.message).toBe(again);
    let p = await loadProject(id);
    expect([p.parts.length, p.chimneys.length]).toEqual([2, 3]);
    // No keeps all of it.
    await q.answer(false);
    await app.saved();
    p = await loadProject(id);
    expect([p.parts.length, p.chimneys.length]).toEqual([2, 3]);
    // Asked again by the user: Yes to the question that names them deletes them with the building.
    await q.release();
    await app.answerConfirm(true);
    await selectWall(page, 4, 1);
    await tool(page, "tool.deletePart").click();
    p = await waitForProject(id, (p) => p.parts.length === 1);
    expect(p.chimneys.map((c: any) => c.corners[0])).toEqual([{ x: 4, y: 3 }]);
    expect((await app.dialogs()).filter((d) => d.kind === "confirm").at(-1)?.message).toBe(again);
  });

  test("Delete building says when the job was too complex and the objects went by the plan (core objects_by_plan)", async ({ app, page }) => {
    const id = await createExample("hip", "Smazat podle plánu");
    const p0 = await loadProject(id);
    const copy = structuredClone(p0.parts[0]);
    copy.name = "Garáž";
    for (const e of copy.edges) e.start.x += 15;
    p0.parts.push(copy);
    p0.chimneys = [chimney(4, 3), chimney(19, 3)];
    await bridge("save_project", { id, project: p0 });
    // The core's answers as on a job too complex to calculate (the flag
    // only; a job that heavy takes the work bound's time to refuse).
    const byPlan = async (route: import("@playwright/test").Route) => {
      const res = await route.fetch();
      const body = await res.json();
      if (body.ok && typeof body.ok === "object" && "objects_by_plan" in body.ok) body.ok.objects_by_plan = true;
      await route.fulfill({ response: res, body: JSON.stringify(body) });
    };
    await page.route(/\/(item_geometry|delete_part|transform_part)$/, byPlan);
    await openEditor(app, "Smazat podle plánu");
    await selectWall(page, 4, 1);
    await app.answerConfirm(true);
    await tool(page, "tool.deletePart").click();
    await waitForProject(id, (p) => p.parts.length === 1);
    const asked = (await app.dialogs()).filter((d) => d.kind === "confirm").at(-1)?.message ?? "";
    expect(asked).toBe(`${cs("editor.confirmDeletePartObjects", { name: "Garáž", what: cs("res.obj.chimneys", { n: 1 }) })}\n\n${cs("editor.objectsByPlan")}`);
    await expect(app.toasts().filter({ hasText: cs("editor.objectsByPlan") })).toHaveCount(1);
  });

  test("a dragged building draws the roof windows it carries by the core's rule, also one whose corner lies in the overhang (review, drag preview)", async ({ app, page }) => {
    const id = await createExample("hip", "Okno při tažení");
    const p0 = await loadProject(id);
    // On the eave face, its lower corner in the overhang outside the walls:
    // "corner within the walls" left it behind while the core moves it.
    p0.windows = [{ x: 5, y: -0.4, width: 0.78, height: 1 }];
    await bridge("save_project", { id, project: p0 });
    await openEditor(app, "Okno při tažení");
    await selectWall(page, 0);
    await expect(page.locator("path.fill.movable")).toHaveCount(1);
    const win = page.locator("path.opening.window").first();
    const w0 = (await win.boundingBox())!;
    const at = await planXY(page, 6, 4);
    await page.mouse.move(at.x, at.y);
    await page.mouse.down();
    for (let i = 1; i <= 6; i++) await page.mouse.move(at.x + 20 * i, at.y);
    // Each poll is a drag step (1 px back and forth): the drawing takes the core's answer once it is in.
    let k = 0;
    await expect
      .poll(async () => {
        await page.mouse.move(at.x + 120 + (k++ % 2), at.y);
        return Math.round((await win.boundingBox())!.x - w0.x);
      })
      .toBeGreaterThan(100);
    await page.mouse.up();
    const p = await waitForProject(id, (p) => p.parts[0].edges[0].start.x !== p0.parts[0].edges[0].start.x);
    expect(p.windows[0].x).toBeGreaterThan(5);
  });

  test("Delete on the last building keeps a hand-drawn line and asks what goes, not Clear (U8)", async ({ app, page }) => {
    const id = await createExample("hip", "Poslední s čárou");
    const p0 = await loadProject(id);
    p0.chimneys = [chimney(4, 3)];
    p0.manual_lines = [{ code: "T", a: [2, 2, 3], b: [8, 2, 3] }];
    await bridge("save_project", { id, project: p0 });
    await openEditor(app, "Poslední s čárou");
    await selectWall(page, 0);
    await app.answerConfirm(true);
    await tool(page, "tool.deletePart").click();
    const p = await waitForProject(id, (p) => p.parts.length === 0);
    const asked = (await app.dialogs()).filter((d) => d.kind === "confirm").map((d) => d.message);
    expect(asked).toHaveLength(1);
    expect(asked[0]).not.toBe(cs("editor.confirmClear"));
    expect(asked[0]).toContain(`(${cs("res.obj.chimneys", { n: 1 })})`);
    expect(p.chimneys).toHaveLength(0);
    expect(p.manual_lines).toHaveLength(1);
  });

  test("a hand-drawn line of an unusual length is noted in the Results and marked in its bar (U9, core C5)", async ({ app, page }) => {
    const id = await createExample("gable", "Dlouhá čára");
    const p0 = await loadProject(id);
    p0.manual_lines = [{ code: "T", a: [2, 2, 3], b: [8, 2, 3] }, { code: "T", a: [2, 6, 3], b: [8, 6, 3], length: 1250.5 }];
    await bridge("save_project", { id, project: p0 });
    await openEditor(app, "Dlouhá čára");
    const warn = page.locator(".results .warn");
    const v = new Intl.NumberFormat("cs-CZ", { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(1250.5);
    await expect(warn).toContainText(cs("res.warn.unusual_line_length", { n: 2, v }));
    await page.locator("g.manual-line line.hit").nth(1).dispatchEvent("pointerdown", { button: 0 });
    const mb = bar(page, "manual.line");
    await expect(mb.getByTestId("unusual-line-length")).toBeVisible();
    await page.locator("g.manual-line line.hit").nth(0).dispatchEvent("pointerdown", { button: 0 });
    await expect(mb.locator(".which strong")).toHaveText(cs("manual.lineN", { n: 1 }));
    await expect(mb.getByTestId("unusual-line-length")).toHaveCount(0);
  });
});
