// Round-22 TEST, edge-cases class 2 for the new material and tower edits:
// the area by material in Results follows the core after a wall's material
// change, its Undo and Redo, an AI tower whose tier is sheet metal, and the
// Revert of that AI change in the banner. Waits are on the saved file and on
// polls of what is shown against the core's calculation; no sleeps.
import type { Page } from "@playwright/test";
import { bridge, createExample, expect, loadProject, test, waitForProject } from "../support/fixtures";
import { bar, firstArea, openEditor, selectWall, tool } from "../support/editor";
import { cs } from "../support/i18n";

const core = async (id: string) => await bridge<any>("calc", { project: await loadProject(id) });
const parse = (s: string) => Number(s.replace(/m²/, "").replace(/\s/g, "").replace(",", "."));
/** The Results rows under "area by material": [name, area]. */
async function byMaterial(page: Page): Promise<string> {
  const head = page.locator(".results h4", { hasText: cs("res.byMaterial") });
  if ((await head.count()) === 0) return "none";
  const rows = page.locator(".results h4:has-text('" + cs("res.byMaterial") + "') + table tr");
  const n = await rows.count();
  const out: string[] = [];
  for (let i = 0; i < n; i++) out.push(parse((await rows.nth(i).locator("td.v").textContent()) ?? "").toFixed(2));
  return out.join(";");
}
async function coreByMaterial(id: string): Promise<string> {
  const r = await core(id);
  const m = (r.totals.area_by_material ?? []).filter(([, a]: [number, number]) => Math.abs(a) >= 0.005);
  if (!(m.length > 1 || (m.length === 1 && m[0][0] !== 1))) return "none";
  return m.map(([, a]: [number, number]) => a.toFixed(2)).join(";");
}
async function matches(page: Page, id: string, what: string) {
  await expect.poll(async () => (await byMaterial(page)) === (await coreByMaterial(id)) ? "same" : `${await byMaterial(page)} vs ${await coreByMaterial(id)}`, { message: what, timeout: 10000 }).toBe("same");
}

test("r22 C2-m: a wall's material, its Undo and Redo: the area by material follows the core", async ({ app, page }) => {
  const id = await createExample("hip", "R22 plech");
  await openEditor(app, "R22 plech");
  await firstArea(page);
  await page.locator("aside .tabs").getByRole("tab", { name: cs("dock.results") }).click();
  expect(await byMaterial(page)).toBe("none");
  await selectWall(page, 0);
  const def = bar(page, "def.title");
  await def.getByLabel(cs("edge.material")).selectOption("2");
  await waitForProject(id, (p) => p.parts[0].edges[0].material === 2);
  await matches(page, id, "after the material change");
  expect(await byMaterial(page)).not.toBe("none");
  await tool(page, "editor.undo").click();
  await waitForProject(id, (p) => (p.parts[0].edges[0].material ?? 1) !== 2);
  await matches(page, id, "after undo");
  await tool(page, "editor.redo").click();
  await waitForProject(id, (p) => p.parts[0].edges[0].material === 2);
  await matches(page, id, "after redo");
});

test("r22 C2-t: an AI tower of sheet metal and its Revert: the area by material follows the core", async ({ app, page, mcp }) => {
  const id = await createExample("hip", "R22 vez plech");
  await openEditor(app, "R22 vez plech");
  await firstArea(page);
  const r = await (mcp as any).tryCall("set_tower", { id, summary: "probe", preset: "pyramid", center: [6, 4], width: 2, base_height: 12,
    tiers: [{ rise: 3, top_width: 0, material: 2 }] });
  expect(r.isError, r.text).toBe(false);
  await waitForProject(id, (p) => (p.towers ?? []).length === 1);
  await expect(page.locator(".review")).toBeVisible({ timeout: 15000 });
  await page.locator("aside .tabs").getByRole("tab", { name: cs("dock.results") }).click();
  await matches(page, id, "after the AI tower");
  expect(await byMaterial(page)).not.toBe("none");
  await page.locator(".review").getByRole("button", { name: cs("ai.revert") }).click();
  await waitForProject(id, (p) => (p.towers ?? []).length === 0);
  await page.locator("aside .tabs").getByRole("tab", { name: cs("dock.results") }).click();
  await matches(page, id, "after the Revert");
  expect(await byMaterial(page)).toBe("none");
});
