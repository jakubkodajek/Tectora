// The tower and dormer dialogs' Delete in the footer (PR #64): it removes the
// object the dialog shows. Both ask first and keep the dialog (with what was
// typed) when the answer is No. The tower's question is round-23 owner
// decision 6 (a tower asks like a dormer); this file pinned the silent delete
// until audit r24 UX-2302 / TEST-2305.
import { bar, clickPlan, confirmDormer, openEditor, planXY, tool } from "../support/editor";
import { createExample, expect, test, waitForProject } from "../support/fixtures";
import { cs } from "../support/i18n";

test("the tower dialog's Delete asks first: No keeps the dialog and what was typed, Yes removes the tower", async ({ app, page }) => {
  const id = await createExample("hip", "Věž smazat");
  await openEditor(app, "Věž smazat");
  await tool(page, "tool.tower").click();
  const at = await planXY(page, 6, 4);
  await page.mouse.click(at.x, at.y);
  await page.getByTestId("tower-ok").click();
  await waitForProject(id, (p) => (p.towers ?? []).length === 1);
  // A new tower's dialog has no Delete.
  await tool(page, "tool.tower").click();
  const at2 = await planXY(page, 3, 4);
  await page.mouse.click(at2.x, at2.y);
  await expect(page.getByRole("dialog", { name: cs("tower.dialogNew") })).toBeVisible();
  await expect(page.getByTestId("tower-dialog-delete")).toHaveCount(0);
  await page.getByRole("dialog").getByRole("button", { name: cs("common.cancel"), exact: true }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.keyboard.press("Escape");

  // The tower is selected by its own spot: the pointer already rests over
  // the plan, where the status bar may show no coordinates to read again.
  await page.mouse.click(at.x, at.y);
  await page.getByTestId("tower-bar").getByRole("button", { name: cs("tower.edit") }).click();
  const dlg = page.getByRole("dialog");
  await expect(dlg).toBeVisible();
  const name = dlg.getByLabel(cs("tower.label"));
  await name.fill("Kaple");

  await app.answerConfirm(false);
  await page.getByTestId("tower-dialog-delete").click();
  await expect.poll(() => page.evaluate(() => (window as any).__e2e.dialogs.length)).toBe(1);
  await expect(dlg).toBeVisible();
  await expect(name).toHaveValue("Kaple");
  expect((await waitForProject(id, (p) => (p.towers ?? []).length === 1)).towers!.length).toBe(1);

  await app.answerConfirm(true);
  await page.getByTestId("tower-dialog-delete").click();
  await expect.poll(() => page.evaluate(() => (window as any).__e2e.dialogs.length)).toBe(2);
  await expect(dlg).toHaveCount(0);
  await waitForProject(id, (p) => (p.towers ?? []).length === 0);
  expect(app.errors).toEqual([]);
});

test("the dormer dialog's Delete asks first: No keeps the dialog, Yes removes the dormer", async ({ app, page }) => {
  const id = await createExample("hip", "Vikýř smazat");
  await openEditor(app, "Vikýř smazat");
  await tool(page, "tool.dormer").click();
  await clickPlan(page, 4, 1);
  await confirmDormer(page);
  await waitForProject(id, (p) => p.dormers.length === 1);
  await bar(page, "dormer.title").getByRole("button", { name: cs("dormer.edit") }).click();
  const dlg = page.getByRole("dialog", { name: cs("dormer.n", { n: 1 }) });
  await expect(dlg).toBeVisible();

  await app.answerConfirm(false);
  await page.getByTestId("dormer-dialog-delete").click();
  await expect.poll(() => page.evaluate(() => (window as any).__e2e.dialogs.length)).toBe(1);
  await expect(dlg).toBeVisible();
  expect((await waitForProject(id, (p) => p.dormers.length === 1)).dormers.length).toBe(1);

  await app.answerConfirm(true);
  await page.getByTestId("dormer-dialog-delete").click();
  await expect(dlg).toHaveCount(0);
  await waitForProject(id, (p) => p.dormers.length === 0);
  expect(app.errors).toEqual([]);
});
