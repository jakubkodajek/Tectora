// Audit round 26 (final release pass): a dialog the AI opens over Settings or
// Report a bug is painted on top (UI-2502), and a wall-bar edit is made on
// the wall as it is at its turn, after the core's wall-rule check of the
// edit before it (ERR-2501, HUNT-2501, HUNT-2502). The check is held with
// `page.route` and released (a gate); no sleeps.
import fs from "node:fs";
import path from "node:path";
import type { Locator, Page } from "@playwright/test";
import { E2E_DIR } from "../support/env";
import { hold } from "../support/review";
import { bar, firstArea, openEditor, selectWall } from "../support/editor";
import { bridge, createExample, expect, loadProject, test, waitForProject } from "../support/fixtures";
import { cs } from "../support/i18n";

// TECTORA_SHOTS=<folder>/ saves a screenshot after each test (fix evidence).
test.afterEach(async ({ page }, info) => {
  const dir = process.env.TECTORA_SHOTS;
  if (!dir) return;
  const id = info.title.match(/(HUNT|UX|UI|ERR)-\d+/)?.[0] ?? "r26";
  const n = info.title.replace(/[^a-z0-9]+/gi, "-").slice(0, 40);
  await page.screenshot({ path: `${dir}final-${id}-${n}-${process.env.TECTORA_SHOTS_TAG ?? "after"}.png`, timeout: 10_000 }).catch(() => {});
});

// ---- An AI's folder request over Settings or Report a bug (UI-2502).

/** The dialog the page paints at `dlg`'s own centre, by its label. */
async function paintedAt(page: Page, dlg: Locator): Promise<string> {
  const b = (await dlg.boundingBox())!;
  return page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest('[role="dialog"]')?.getAttribute("aria-label") ?? "", [b.x + b.width / 2, b.y + b.height / 2]);
}
const focusedDialog = (page: Page) => page.evaluate(() => document.activeElement?.closest('[role="dialog"]')?.getAttribute("aria-label") ?? "");

for (const [under, button, title] of [
  ["Settings", "settings.button", "settings.title"],
  ["Report a bug", "report.button", "report.title"],
] as const) {
  test(`UI-2502: an AI's folder request that comes while ${under} is open is painted on top, has the focus and one Escape refuses only it`, async ({ app, page, mcp }) => {
    await app.open();
    const before = (await mcp.call("get_settings")).effective.projects_dir;
    await page.getByRole("button", { name: cs(button), exact: true }).click();
    const lower = page.getByRole("dialog", { name: cs(title) });
    await expect(lower).toBeVisible();
    const other = path.join(E2E_DIR, "r26-folder");
    fs.rmSync(other, { recursive: true, force: true });
    fs.mkdirSync(other, { recursive: true });
    await mcp.call("update_settings", { projects_dir: other, summary: "Use the shared folder" });
    const request = page.getByRole("dialog", { name: cs("folderReq.title") });
    await expect(request).toBeVisible();
    // What has the keys is what the user sees: the request, over the dialog under it.
    await expect.poll(() => paintedAt(page, request)).toBe(cs("folderReq.title"));
    await expect.poll(() => focusedDialog(page)).toBe(cs("folderReq.title"));
    // One Escape: only the request is refused, the folder stays.
    await page.keyboard.press("Escape");
    await expect(request).toHaveCount(0);
    await expect(lower).toBeVisible();
    expect((await mcp.call("get_settings")).effective.projects_dir).toBe(before);
    await page.keyboard.press("Escape");
    await expect(lower).toHaveCount(0);
    expect((await mcp.call("get_settings")).effective.projects_dir).toBe(before);
  });
}

// ---- Wall-bar edits made on the wall as it is at their turn (ERR-2501).

/** Gable example: eave wall 1 with a break at 4 m / 20°, gable wall 2 with a half-hip at 5 m / 50° (the reviewer's BrkStale). */
async function breakJob(name: string) {
  const id = await createExample("gable", name);
  const p = await loadProject(id);
  p.parts[0].edges[0].breaks = [{ height: 4, pitch_deg: 20 }];
  p.parts[0].edges[1].half_hip = { height: 5, pitch_deg: 50 };
  await bridge("save_project", { id, project: p });
  return id;
}

test.describe("the next break or half-hip field while the wall rules answer", () => {
  test("ERR-2501: break height 5, Tab, pitch above 25, Enter: the file has the break at 5 m and 25°", async ({ app, page }) => {
    const id = await breakJob("R26 zlom");
    await openEditor(app, "R26 zlom");
    await firstArea(page);
    await selectWall(page, 0);
    const def = bar(page, "def.title");
    const checks = await hold(page, "check_wall_rules");
    const h = def.getByLabel(cs("edge.breakHeight", { n: 1 }));
    await h.fill("5");
    await h.press("Tab");
    await expect.poll(() => checks.held()).toBeGreaterThan(0);
    const p = def.getByLabel(cs("edge.breakPitch")).first();
    await expect(p).toBeFocused();
    await p.fill("25");
    await p.press("Enter");
    checks.release();
    const after = await waitForProject(id, (j) => j.parts[0].edges[0].breaks?.[0]?.pitch_deg === 25);
    expect(after.parts[0].edges[0].breaks).toEqual([{ height: 5, pitch_deg: 25 }]);
    await app.saved();
    await expect(app.toasts().filter({ hasText: cs("editor.notMade") })).toHaveCount(0);
  });

  test("ERR-2501: break height 5 then Add break: the first break is at 5 m and the new one above it", async ({ app, page }) => {
    const id = await breakJob("R26 přidat");
    await openEditor(app, "R26 přidat");
    await firstArea(page);
    await selectWall(page, 0);
    const def = bar(page, "def.title");
    const checks = await hold(page, "check_wall_rules");
    const h = def.getByLabel(cs("edge.breakHeight", { n: 1 }));
    await h.fill("5");
    // The press commits the typed height (blur) and adds a break, both waiting for the check.
    await def.getByRole("button", { name: cs("edge.addBreak"), exact: true }).click();
    await expect.poll(() => checks.held()).toBeGreaterThan(0);
    checks.release();
    const after = await waitForProject(id, (j) => (j.parts[0].edges[0].breaks ?? []).length === 2);
    const bs = after.parts[0].edges[0].breaks;
    expect(bs[0]).toEqual({ height: 5, pitch_deg: 20 });
    expect(bs[1].height).toBeGreaterThan(5);
    await app.saved();
  });

  test("ERR-2501: half-hip height 6, Tab, half-hip pitch 45, Enter: the file has the half-hip at 6 m and 45°", async ({ app, page }) => {
    const id = await breakJob("R26 polovalba");
    await openEditor(app, "R26 polovalba");
    await firstArea(page);
    await selectWall(page, 1);
    const def = bar(page, "def.title");
    const checks = await hold(page, "check_wall_rules");
    const h = def.getByLabel(cs("edge.halfHipHeight"));
    await h.fill("6");
    await h.press("Tab");
    await expect.poll(() => checks.held()).toBeGreaterThan(0);
    const p = def.getByLabel(cs("edge.halfHipPitch"));
    await expect(p).toBeFocused();
    await p.fill("45");
    await p.press("Enter");
    checks.release();
    const after = await waitForProject(id, (j) => j.parts[0].edges[1].half_hip?.pitch_deg === 45);
    expect(after.parts[0].edges[1].half_hip).toEqual({ height: 6, pitch_deg: 45 });
    await app.saved();
  });
});

// ---- An eave typed, then Delete corner before the check answers (HUNT-2501).

test("HUNT-2501: eave 3.37 typed on wall 2, then Delete corner with the real mouse: no other wall gets 3.37", async ({ app, page }) => {
  const id = await createExample("hip", "R26 roh");
  const p0 = await loadProject(id);
  expect(p0.parts[0].edges.length).toBe(4);
  expect(p0.parts[0].edges.some((e: any) => e.eave_height === 3.37)).toBe(false);
  await openEditor(app, "R26 roh");
  await firstArea(page);
  await selectWall(page, 1);
  const def = bar(page, "def.title");
  const checks = await hold(page, "check_wall_rules");
  await def.getByTestId("eave-height").fill("3,37");
  // Real mouse: the press blurs the field (its eave goes to the check), then deletes the corner.
  const del = def.getByRole("button", { name: cs("edge.deleteVertex"), exact: true });
  const b = (await del.boundingBox())!;
  await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
  await expect.poll(() => checks.held()).toBeGreaterThan(0);
  await waitForProject(id, (j) => j.parts[0].edges.length === 3);
  checks.release();
  await app.saved();
  // The wall the eave was typed for is gone: the edit ends quietly.
  await expect.poll(async () => (await loadProject(id)).parts[0].edges.map((e: any) => e.eave_height)).toEqual(p0.parts[0].edges.filter((_: any, i: number) => i !== 1).map((e: any) => e.eave_height));
  await expect(app.toasts().filter({ hasText: cs("editor.notMade") })).toHaveCount(0);
});

// ---- "Height and overhang to all" right after a refused eave (HUNT-2502).

test("HUNT-2502: an eave typed above a break, then Height and overhang to all with the real mouse: every other wall keeps its height, one Edit not made", async ({ app, page }) => {
  const id = await createExample("hip", "R26 na vše");
  const p = await loadProject(id);
  const eave = p.parts[0].edges[0].eave_height;
  p.parts[0].edges[0].breaks = [{ height: eave + 1, pitch_deg: 20 }];
  p.parts[0].edges[1].eave_height = eave + 2;
  await bridge("save_project", { id, project: p });
  const before = await loadProject(id);
  await openEditor(app, "R26 na vše");
  await firstArea(page);
  await selectWall(page, 0);
  const def = bar(page, "def.title");
  // Above the break: the wall rules refuse it.
  await def.getByTestId("eave-height").fill(String(eave + 1.5).replace(".", ","));
  const all = def.getByRole("button", { name: cs("edge.heightAll") });
  const b = (await all.boundingBox())!;
  await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
  const refused = app.toasts().filter({ hasText: cs("editor.notMade") });
  await expect(refused).toHaveCount(1);
  await app.saved();
  // Wait for "to all" to have had its turn: the job settles, nothing changed.
  await expect.poll(async () => (await loadProject(id)).parts).toEqual(before.parts);
  await expect(app.toasts().filter({ hasText: cs("edge.heightAllRefused") })).toHaveCount(0);
  await expect(refused).toHaveCount(1);
});
