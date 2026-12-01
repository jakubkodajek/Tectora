// Guards for the round-19 audit (2026-11-24), design A: the review by the
// job's version.
//
// ERR-1801  one Accept ends the review, also when the AI put back a change
//           the user reverted (Accept marks the newest entry shown)
// ARCH-1802 the AI's put-back and its own take-out leave the job as the
//           user left it: no banner
// UX-1801   a received job's history names the sender, not "you"
import fs from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { openEditor } from "../support/editor";
import { bridge, createExample, expect, test, waitForProject } from "../support/fixtures";
import { FILES_DIR } from "../support/env";
import { cs } from "../support/i18n";

// TECTORA_SHOTS=<folder>/ saves a screenshot after each test (fix evidence).
test.afterEach(async ({ page }, info) => {
  const dir = process.env.TECTORA_SHOTS;
  if (!dir) return;
  const id = info.title.match(/(HUNT|UX|UI|ERR|TEST|ARCH)-\d+/)?.[0] ?? "r19";
  await page.screenshot({ path: `${dir}r19-${id}-${process.env.TECTORA_SHOTS_TAG ?? "after"}.png`, timeout: 10_000 }).catch(() => {});
});

const review = (page: Page) => page.locator(".review");
const errorToasts = (page: Page) => page.locator(".stack .toast.error");
const dockTab = (page: Page, key: string) => page.locator("aside .tabs").getByRole("tab", { name: cs(key) });
const entries = (page: Page) => page.getByTestId("history-entry");

type Logged = { ts_ms: number; actor: string; summary: string };
const newest = async (id: string) => (await bridge<Logged[]>("project_activity", { id }))[0];

test.describe("round 19: the review by the job's version", () => {
  test("one Accept ends the review after the AI put back a change the user reverted (ERR-1801)", async ({ app, page, mcp }) => {
    const name = "R19 přijmout";
    const id = await createExample("gable", name);
    await openEditor(app, name);
    await mcp.call("update_job", { id, notes: "Od AI", summary: "Poznámka od AI" });
    await expect(review(page)).toContainText("Poznámka od AI");
    await review(page).getByRole("button", { name: cs("review.accept") }).click();
    await expect(review(page)).toHaveCount(0);
    await mcp.call("update_job", { id, customer: "AI Zákazník", summary: "Zákazník od AI" });
    await expect(review(page)).toContainText("Zákazník od AI");
    await review(page).getByRole("button", { name: cs("ai.revert"), exact: true }).click();
    await waitForProject(id, (p) => !p.job.customer);
    await expect(review(page)).toHaveCount(0);
    const r = await newest(id);
    await mcp.call("revert_to", { id, ts_ms: r.ts_ms, summary: "Vracím zákazníka." });
    await waitForProject(id, (p) => p.job.customer === "AI Zákazník");
    await expect(review(page)).toBeVisible();
    await expect.poll(async () => (await newest(id)).summary).toContain("Vracím zákazníka.");
    // The editor has shown the AI's put-back: one Accept covers it. The gate
    // is the job the editor shows, not the file or the log: the store logs
    // before it writes the file, so the banner can come up from a review
    // read while the editor still has the job from before the put-back, and
    // an Accept covers only what the editor has shown (`seenTs`, design B).
    // On a loaded CI runner the click landed in that window. The banner's
    // arrival can switch the dock back to the AI tab, so the tab is chosen
    // again until the field shows the put-back.
    const customer = page.locator("aside .job").getByLabel(cs("job.customer"));
    await expect(async () => {
      await dockTab(page, "dock.job").click();
      await expect(customer).toHaveValue("AI Zákazník", { timeout: 500 });
    }).toPass();
    await review(page).getByRole("button", { name: cs("review.accept") }).click();
    await expect(review(page)).toHaveCount(0);
    expect((await mcp.call("get_review", { id })).pending).toBeNull();
    // It stays ended after the history is read again.
    await page.waitForTimeout(300);
    await expect(review(page)).toHaveCount(0);
    await expect(errorToasts(page)).toHaveCount(0);
  });

  test("the AI's put-back of what the user reverted and its own take-out of it leave no banner (ARCH-1802)", async ({ app, page, mcp }) => {
    const name = "R19 tam a zpět";
    const id = await createExample("gable", name);
    await openEditor(app, name);
    await mcp.call("update_job", { id, notes: "Od AI", summary: "Poznámka od AI" });
    await expect(review(page)).toContainText("Poznámka od AI");
    await review(page).getByRole("button", { name: cs("review.accept") }).click();
    await expect(review(page)).toHaveCount(0);
    const a1 = await newest(id);
    await bridge("revert_last_change", { id, expectTs: a1.ts_ms });
    await waitForProject(id, (p) => !p.notes);
    const r = await newest(id);
    await mcp.call("revert_to", { id, ts_ms: r.ts_ms, summary: "Vracím poznámku." });
    await waitForProject(id, (p) => p.notes === "Od AI");
    await expect(review(page)).toBeVisible();
    const p = await newest(id);
    await mcp.call("revert_to", { id, ts_ms: p.ts_ms, summary: "Přece ne." });
    await waitForProject(id, (q) => !q.notes);
    await expect(review(page)).toHaveCount(0);
    expect((await mcp.call("get_review", { id })).pending).toBeNull();
    await expect(errorToasts(page)).toHaveCount(0);
  });

  test("a received job's history names the sender for the sender's own revert (UX-1801)", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "R19 odeslaná");
    await mcp.call("update_job", { id, notes: "Od AI", summary: "Poznámka od AI" });
    const a1 = await newest(id);
    await bridge("revert_last_change", { id, expectTs: a1.ts_ms });
    await waitForProject(id, (p) => !p.notes);
    fs.mkdirSync(FILES_DIR, { recursive: true });
    const file = path.join(FILES_DIR, "r19-odeslana.tectorajob");
    await bridge("export_job", { id, path: file });
    const got = (await bridge<{ id: string }>("import_job", { path: file })).id;
    const received = await bridge<any>("load_project", { id: got });
    received.name = "R19 přijatá";
    await bridge("save_project", { id: got, project: received });
    // The app follows the AI's live job on start: back to the library first.
    await app.open();
    const back = page.getByRole("button", { name: cs("editor.back") }).first();
    if (await back.isVisible()) await back.click();
    await app.openJob("R19 přijatá");
    await expect(review(page)).toHaveCount(0);
    await dockTab(page, "dock.ai").click();
    const revertRow = entries(page).filter({ hasText: "Poznámka od AI" }).first();
    await expect(revertRow).toBeVisible();
    const who = entries(page).locator(".who");
    await expect(who.filter({ hasText: cs("ai.receivedUser") }).first()).toBeVisible();
    await expect(who.filter({ hasText: cs("ai.you") })).toHaveCount(0);
    await expect(errorToasts(page)).toHaveCount(0);
  });
});
