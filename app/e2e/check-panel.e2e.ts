// The findings panel of the AI tab and its plan marks (plan
// target/work/check-session/plan.md, design 7, AC 16 and 17). The checker
// works over the project's MCP server (`tectora mcp`, the `mcp` fixture);
// the user answers in the app through the preview bridge, which calls the
// same core operations as the Tauri commands.
//
// Every wait is a gate on what the page or the bridge shows (an element, an
// attribute, an answer), never a fixed hold; buttons are pressed with the
// real mouse at their centre, so a covered or inert control fails the test
// (lesson 2026-11-24).
//
// Selectors assumed (the implementation adds them; the report lists them):
//   panel             aside region named `ck.title` (exact)
//   finding row       [data-finding="<id>"] with data-decision="confirmed|dismissed|"
//   unsure row        [data-unsure="<reading id>"] with data-confirmed="true|false"
//   row's select      [data-action="select"] inside the row
//   buttons           by role and name: ck.confirm, ck.dismiss, ck.undo,
//                     ck.unsureConfirm, ck.end, ck.allowRound
//   plan marks        svg g.check-mark[data-finding="<id>"] / [data-unsure="<id>"],
//                     class `gone` for a target no longer in the job
//   review banner     its line `review.findings` (a button that opens the AI tab)
import type { Locator, Page } from "@playwright/test";
import { bar, plan } from "./editor";
import fs from "node:fs";
import path from "node:path";
import { bridge, createExample, expect, test } from "./fixtures";
import { LIBRARY_DIR } from "./env";
import { cs } from "./i18n";

const dockTab = (page: Page, key: string) => page.locator("aside .tabs").getByRole("tab", { name: cs(key) });
const panel = (page: Page) => page.locator("aside").getByRole("region", { name: cs("ck.title"), exact: true });
const findingRow = (page: Page, id: number) => panel(page).locator(`[data-finding="${id}"]`);
const marks = (page: Page) => plan(page).locator("g.check-mark");
/** A row button by its accessible name: its word and the finding's number (fix-b1 K8, UI-004). */
const act = (row: Locator, key: string, n: number) => row.getByRole("button", { name: cs("ck.aria.finding", { act: cs(key), n }), exact: true });

const CHECKLIST = ["scale", "outline", "eave_heights", "overhang", "roof_form", "counts", "readings", "roof_check"];

/** Presses `target` with the real mouse at its centre (a covered or inert control gets nothing). */
async function press(page: Page, target: Locator) {
  await target.scrollIntoViewIfNeeded();
  await expect(target).toBeVisible();
  const b = (await target.boundingBox())!;
  await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
}

/** The check state as the app's command reads it. */
const checkStatus = (id: string) => bridge<any>("check_status", { id });

/** Accepts every change of job `id` so far (the AI's evidence opens a review). */
async function acceptAll(id: string) {
  const log = await bridge<{ ts_ms: number }[]>("project_activity", { id });
  await bridge("accept_changes", { id, tsMs: log.reduce((m, a) => Math.max(m, a.ts_ms), 0) });
}

/** `finish_check` answers for the check `start` opened: `findings` answered `finding`, the rest ok. */
function answers(start: any, findings: string[]) {
  return {
    check_id: start.check_id,
    summary: "Zkontrolováno",
    checklist: CHECKLIST.map((item) => ({
      item,
      result: findings.includes(item) ? "finding" : "ok",
      note: `${item}: prohlédnuto`,
      ...(item === "counts" ? { counted: { dormers: start.job.dormers, windows: start.job.windows, chimneys: start.job.chimneys } } : {}),
    })),
    readings: (start.readings ?? []).map((r: any) => ({ id: r.id, value: 0.5 })),
    rechecked: (start.earlier_findings ?? []).map((f: any) => ({ finding: f.id, resolved: false, note: "stále stejně" })),
  };
}

/** One finding of check `checkId` on wall `wall` of building 0. */
const reportOn = (mcp: any, checkId: string, wall: number, checklist = "overhang") =>
  mcp.call("report_finding", {
    check_id: checkId,
    summary: `Stěna ${wall + 1} neodpovídá výkresu.`,
    severity: "error",
    checklist,
    target: { part: 0, wall },
    expected: 0.8,
    actual: 0.5,
    unit: "m",
  });

/**
 * A gable job with one unsure reading (overhang of wall 2) and a finished
 * check with two findings, on walls 1 and 2: its id and the finding ids.
 */
async function checkedJob(mcp: any, name: string): Promise<{ id: string; f: number[] }> {
  const id = await createExample("gable", name);
  await mcp.call("set_evidence", {
    id,
    summary: "Hodnoty z výkresu",
    sheets: [],
    readings: [{ kind: "overhang", value: 0.5, text: "0,50", part: 0, wall: 1, unsure: true, note: "za okapem" }],
  });
  await acceptAll(id);
  const start = await mcp.call("start_check", { id, summary: "Kontrola podle výkresů" });
  const a = await reportOn(mcp, start.check_id, 0, "overhang");
  const b = await reportOn(mcp, start.check_id, 1, "roof_form");
  const fin = await mcp.call("finish_check", answers(start, ["overhang", "roof_form"]));
  expect(fin.result).toBe("findings");
  return { id, f: [a.finding.id, b.finding.id] };
}

/** An AI write to job `id` (the builder's fix). */
const aiWrite = (mcp: any, id: string, pitch: number) =>
  mcp.tryCall("update_edges", { id, summary: "Sklon podle řezu", changes: [{ index: 0, pitch_deg: pitch }] });

test.describe("findings panel", () => {
  test("a finished check lists its findings and unsure value, marks them in the plan, and takes the user's answers", async ({ app, page, mcp }) => {
    const { id, f } = await checkedJob(mcp, "Kontrola nálezů");
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola nálezů");
    await press(page, dockTab(page, "dock.ai"));
    const box = panel(page);
    await expect(box).toBeVisible();
    await expect(box.locator("[data-finding]")).toHaveCount(2);
    await expect(box.locator("[data-unsure]")).toHaveCount(1);
    // Three marks: two findings with their numbers, the unsure value with ?.
    await expect(marks(page)).toHaveCount(3);
    await expect(plan(page).locator(`g.check-mark[data-finding="${f[0]}"]`)).toContainText(String(f[0]));
    await expect(plan(page).locator("g.check-mark[data-unsure]")).toContainText("?");

    // A row press selects its wall, as a plan pick does.
    await press(page, findingRow(page, f[1]).locator("[data-action='select']"));
    await expect(bar(page, "def.title").locator(".which strong")).toHaveText(cs("def.wall", { n: 2 }));

    // Confirm the first.
    await press(page, act(findingRow(page, f[0]), "ck.confirm", f[0]));
    await expect(findingRow(page, f[0])).toHaveAttribute("data-decision", "confirmed");
    await expect(act(findingRow(page, f[0]), "ck.undo", f[0])).toBeVisible();
    // Dismiss the second: its mark goes.
    await press(page, act(findingRow(page, f[1]), "ck.dismiss", f[1]));
    await expect(findingRow(page, f[1])).toHaveAttribute("data-decision", "dismissed");
    await expect(findingRow(page, f[1])).toContainText(cs("ck.dismissed"));
    await expect(plan(page).locator(`g.check-mark[data-finding="${f[1]}"]`)).toHaveCount(0);
    await expect(marks(page)).toHaveCount(2);
    // Stored in the core, not in the page.
    await expect.poll(async () => (await checkStatus(id)).findings.map((x: any) => x.decision?.decision ?? null)).toEqual(["confirmed", "dismissed"]);

    // They survive a reload.
    await page.reload();
    await app.openJob("Kontrola nálezů");
    await press(page, dockTab(page, "dock.ai"));
    await expect(findingRow(page, f[0])).toHaveAttribute("data-decision", "confirmed");
    await expect(findingRow(page, f[1])).toHaveAttribute("data-decision", "dismissed");
    await expect(marks(page)).toHaveCount(2);

    // Undo the dismissal: the mark is back.
    await press(page, act(findingRow(page, f[1]), "ck.undo", f[1]));
    await expect(findingRow(page, f[1])).toHaveAttribute("data-decision", "");
    await expect(plan(page).locator(`g.check-mark[data-finding="${f[1]}"]`)).toHaveCount(1);

    // Confirm the unsure value.
    const u = box.locator("[data-unsure]");
    await press(page, u.getByRole("button", { name: cs("ck.aria.reading", { act: cs("ck.unsureConfirm"), what: cs("chk.what.overhang", { n: 2, p: "" }) }), exact: true }));
    await expect(u).toHaveAttribute("data-confirmed", "true");
    await expect.poll(async () => (await checkStatus(id)).unsure[0].confirmed).toBe(true);
    expect(app.errors).toEqual([]);
  });

  test("a finding reported while the job is open appears without a reload; End check frees the job for the AI", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "Kontrola běží");
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola běží");
    await press(page, dockTab(page, "dock.ai"));
    const start = await mcp.call("start_check", { id, summary: "Kontrola podle výkresů" });
    // Gate: the `check-changed` event brings the open check in.
    const box = panel(page);
    await expect(box).toBeVisible();
    // "A check is running (Claude (check), …)": the sentence up to its first value.
    await expect(box).toContainText(cs("ck.open", { who: "\u0000", time: "\u0000" }).split("\u0000")[0].trim());
    await expect(box).toContainText(cs("ai.role.check", { who: "Claude" }));
    const end = box.getByRole("button", { name: cs("ck.end"), exact: true });
    await expect(end).toBeVisible();
    // The AI cannot change the job meanwhile.
    const refused = await aiWrite(mcp, id, 35);
    expect(refused.isError).toBe(true);
    expect(refused.text.startsWith("check_open:"), refused.text).toBe(true);
    // A finding reported now shows up (event, no reload).
    const r = await reportOn(mcp, start.check_id, 0);
    await expect(findingRow(page, r.finding.id)).toHaveCount(1);
    // End check: the check closes as the user's and the AI may write.
    await press(page, end);
    await expect(end).toHaveCount(0);
    await expect.poll(async () => (await checkStatus(id)).state).not.toBe("open");
    const s = await checkStatus(id);
    expect(s.last_check.end).toBe("cancelled");
    expect(s.last_check.ended_by).toBe("user");
    const ok = await aiWrite(mcp, id, 36);
    expect(ok.isError, ok.text).toBe(false);
    expect(app.errors).toEqual([]);
  });

  test("pressing a plan mark opens the AI tab at its finding (UI-001)", async ({ app, page, mcp }) => {
    const { f } = await checkedJob(mcp, "Kontrola značky");
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola značky");
    // Another tab first: the press brings the AI tab.
    await press(page, dockTab(page, "dock.results"));
    const ring = plan(page).locator(`g.check-mark[data-finding="${f[1]}"] circle`);
    await press(page, ring);
    await expect(dockTab(page, "dock.ai")).toHaveAttribute("aria-selected", "true");
    await expect(findingRow(page, f[1])).toBeFocused();
    // The wall under the ring was not picked instead.
    await expect(bar(page, "def.title")).toContainText(cs("def.none"));
    expect(app.errors).toEqual([]);
  });

  test("the panel stops saying a check runs once it expires, with nothing else happening (ERR-002)", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "Kontrola vyprší");
    await mcp.call("start_check", { id, summary: "Kontrola podle výkresů" });
    // The checker's last call 29 min 57 s ago: the check expires in 3 s.
    const file = path.join(LIBRARY_DIR, ".activity", `${id}.check.json`);
    const v = JSON.parse(fs.readFileSync(file, "utf8"));
    const ago = 30 * 60_000 - 3_000;
    v.open.started_ms -= ago;
    v.open.last_call_ms -= ago;
    fs.writeFileSync(file, JSON.stringify(v));
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola vyprší");
    await press(page, dockTab(page, "dock.ai"));
    const box = panel(page);
    const running = cs("ck.open", { who: "\u0000", time: "\u0000" }).split("\u0000")[0].trim();
    await expect(box).toContainText(running);
    await expect(box.getByRole("button", { name: cs("ck.end"), exact: true })).toBeVisible();
    // Gate: the panel's own state, no event and no other act meanwhile.
    await expect(box).toContainText(cs("ck.expired"), { timeout: 15_000 });
    await expect(box).not.toContainText(running);
    expect(app.errors).toEqual([]);
  });

  test("a handed-over job offers Allow another fix round, and pressing it lets the AI fix again", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "Kontrola předána");
    for (let n = 0; n < 3; n++) {
      const start = await mcp.call("start_check", { id, summary: `Kontrola ${n + 1}` });
      await reportOn(mcp, start.check_id, n);
      await mcp.call("finish_check", answers(start, ["overhang"]));
    }
    expect((await checkStatus(id)).state).toBe("handed_over");
    const before = await aiWrite(mcp, id, 35);
    expect(before.isError).toBe(true);
    expect(before.text.startsWith("fix_rounds_used:"), before.text).toBe(true);

    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola předána");
    await press(page, dockTab(page, "dock.ai"));
    const box = panel(page);
    await expect(box).toContainText(cs("ck.handedOver"));
    const allow = box.getByRole("button", { name: cs("ck.allowRound"), exact: true });
    await press(page, allow);
    await expect.poll(async () => (await checkStatus(id)).cycle.handed_over).toBe(false);
    await expect(allow).toHaveCount(0);
    const after = await aiWrite(mcp, id, 36);
    expect(after.isError, after.text).toBe(false);
    expect(app.errors).toEqual([]);
  });

  test("the review banner counts the open findings and opens the AI tab", async ({ app, page, mcp }) => {
    const { id } = await checkedJob(mcp, "Kontrola banner");
    // An AI fix after the check: the banner shows, with the findings line.
    const fix = await aiWrite(mcp, id, 35);
    expect(fix.isError, fix.text).toBe(false);
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola banner");
    const line = page.getByRole("button", { name: cs("review.findings", { n: 2 }) });
    await press(page, line);
    await expect(panel(page)).toBeVisible();
    await expect(panel(page).locator("[data-finding]")).toHaveCount(2);
    expect(app.errors).toEqual([]);
  });

  test("the history does not call itself empty above a check's events (UI-003)", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "Kontrola bez změn");
    const start = await mcp.call("start_check", { id, summary: "Kontrola podle výkresů" });
    await mcp.call("finish_check", answers(start, []));
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola bez změn");
    await press(page, dockTab(page, "dock.ai"));
    // Gate: the check's events are drawn in the history.
    await expect(page.locator("aside [data-testid=history-event]").first()).toBeVisible();
    await expect(page.locator("aside")).not.toContainText(cs("ai.noHistory"));
    expect(app.errors).toEqual([]);
  });

  test("the checker's name stays on one line inside the header pill (UI-005)", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "Kontrola pilulka");
    for (const [locale, width, height] of [["de", 1024, 700], ["cs", 600, 420]] as const) {
      await page.setViewportSize({ width, height });
      await app.open({ locale, prefs: { followAi: false } });
      await app.openJob("Kontrola pilulka");
      await mcp.call("start_check", { id, summary: "Kontrola podle výkresů" });
      const pill = page.locator("header .ai-pill");
      const name = pill.locator("strong");
      // Gate: the live status names the checker.
      await expect(name).toBeVisible();
      const p = (await pill.boundingBox())!;
      const n = (await name.boundingBox())!;
      expect(n.y, `${locale} ${width}: name top inside the pill`).toBeGreaterThanOrEqual(p.y);
      expect(n.y + n.height, `${locale} ${width}: name bottom inside the pill`).toBeLessThanOrEqual(p.y + p.height);
      await bridge("end_check", { id });
    }
    expect(app.errors).toEqual([]);
  });

  test("a double click on a finding's Undo or Dismiss answers once (ERR-001)", async ({ app, page, mcp }) => {
    const { id, f } = await checkedJob(mcp, "Kontrola dvojklik");
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola dvojklik");
    await press(page, dockTab(page, "dock.ai"));
    const decisions = async () => (await checkStatus(id)).findings.map((x: any) => x.decision?.decision ?? null);
    const row = findingRow(page, f[0]);
    await press(page, act(row, "ck.confirm", f[0]));
    await expect(row).toHaveAttribute("data-decision", "confirmed");

    // Two presses at the spot of Undo, the second after the first's answer
    // has put Confirm / Dismiss in its place (gate: the row's state).
    const undo = act(row, "ck.undo", f[0]);
    await undo.scrollIntoViewIfNeeded();
    const u = (await undo.boundingBox())!;
    await page.mouse.click(u.x + u.width / 2, u.y + u.height / 2);
    await expect(row).toHaveAttribute("data-decision", "");
    await page.mouse.click(u.x + u.width / 2, u.y + u.height / 2);
    // A real double click (second press with click count 2) on Dismiss of the other row.
    const other = findingRow(page, f[1]);
    const dismiss = act(other, "ck.dismiss", f[1]);
    await dismiss.scrollIntoViewIfNeeded();
    const d = (await dismiss.boundingBox())!;
    await page.mouse.dblclick(d.x + d.width / 2, d.y + d.height / 2);
    await expect(other).toHaveAttribute("data-decision", "dismissed");
    // Gate: one later act of the user, elsewhere, is in the core: the presses before it were too.
    const u2 = panel(page).locator("[data-unsure]");
    await press(page, u2.getByRole("button", { name: cs("ck.aria.reading", { act: cs("ck.unsureConfirm"), what: cs("chk.what.overhang", { n: 2, p: "" }) }), exact: true }));
    await expect.poll(async () => (await checkStatus(id)).unsure[0].confirmed).toBe(true);
    expect(await decisions()).toEqual([null, "dismissed"]);
    await expect(row).toHaveAttribute("data-decision", "");
    await expect(other).toHaveAttribute("data-decision", "dismissed");
    expect(app.errors).toEqual([]);
  });

  test("keyboard answers keep their place in the row and name the finding", async ({ app, page, mcp }) => {
    const { f } = await checkedJob(mcp, "Kontrola klávesnicí");
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola klávesnicí");
    await press(page, dockTab(page, "dock.ai"));
    const row = findingRow(page, f[0]);
    await expect(row).toBeVisible();
    // From the row's link, Tab reaches its Confirm (the keyboard's focus ring).
    await row.locator("[data-action='select']").focus();
    await page.keyboard.press("Tab");
    await expect(act(row, "ck.confirm", f[0])).toBeFocused();
    // Confirm: the focus is on the Undo that took its place, in the same row.
    await page.keyboard.press("Enter");
    await expect(row).toHaveAttribute("data-decision", "confirmed");
    await expect(act(row, "ck.undo", f[0])).toBeFocused();
    // Undo: back on Confirm of the same row.
    await page.keyboard.press("Enter");
    await expect(row).toHaveAttribute("data-decision", "");
    await expect(act(row, "ck.confirm", f[0])).toBeFocused();
    // Dismiss from the keyboard: on its Undo.
    await page.keyboard.press("Tab");
    await expect(act(row, "ck.dismiss", f[0])).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(row).toHaveAttribute("data-decision", "dismissed");
    await expect(act(row, "ck.undo", f[0])).toBeFocused();
    // The unsure value: Confirm value, then its Undo has the focus.
    const u = panel(page).locator("[data-unsure]");
    const what = cs("chk.what.overhang", { n: 2, p: "" });
    const confirmValue = u.getByRole("button", { name: cs("ck.aria.reading", { act: cs("ck.unsureConfirm"), what }), exact: true });
    const second = findingRow(page, f[1]);
    await act(second, "ck.dismiss", f[1]).focus();
    for (let n = 0; n < 10 && !(await confirmValue.evaluate((e) => e === document.activeElement)); n++) await page.keyboard.press("Tab");
    await expect(confirmValue).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(u).toHaveAttribute("data-confirmed", "true");
    await expect(u.getByRole("button", { name: cs("ck.aria.reading", { act: cs("ck.undo"), what }), exact: true })).toBeFocused();
    expect(app.errors).toEqual([]);
  });

  // auto-check (plan target/work/auto-check/plan.md, AC 13): a check the
  // chat that built the roof made itself (`mode` `same_chat`) is shown as
  // not independent, with no passed mark, and its history rows name the
  // mode. The pass is made in the check file: a pass needs a roof plan the
  // example has not, and the state is the core's either way.
  test("a same-chat pass says it was not independent and gets no passed mark", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "Kontrola vlastní");
    const start = await mcp.call("start_check", { id, summary: "Kontrola podle výkresů", mode: "same_chat" });
    expect(start.mode).toBe("same_chat");
    await mcp.call("finish_check", answers(start, []));
    const file = path.join(LIBRARY_DIR, ".activity", `${id}.check.json`);
    const v = JSON.parse(fs.readFileSync(file, "utf8"));
    const last = v.checks[v.checks.length - 1];
    expect(last.mode).toBe("same_chat");
    last.result.incomplete = false;
    last.result.passed = true;
    last.result.missing_evidence = [];
    fs.writeFileSync(file, JSON.stringify(v));
    const s = await checkStatus(id);
    expect(s.state).toBe("passed");
    expect(s.independent).toBe(false);
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola vlastní");
    await press(page, dockTab(page, "dock.ai"));
    const box = panel(page);
    await expect(box).toContainText(cs("ck.notIndependent"));
    await expect(box).toContainText(cs("ck.passed"));
    await expect(box.locator("i.mark.passed")).toHaveCount(0);
    // The history's rows of the check end with its mode.
    const events = page.locator("aside [data-testid=history-event]");
    await expect(events.first()).toBeVisible();
    await expect(events.filter({ hasText: cs("ck.mode.same_chat") })).toHaveCount(2);
    expect(app.errors).toEqual([]);
  });

  test("a check by a subagent shows no not-independent line and names its mode in the history", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "Kontrola agentem");
    const start = await mcp.call("start_check", { id, summary: "Kontrola podle výkresů", mode: "subagent" });
    await reportOn(mcp, start.check_id, 0);
    await mcp.call("finish_check", answers(start, ["overhang"]));
    await app.open({ prefs: { followAi: false } });
    await app.openJob("Kontrola agentem");
    await press(page, dockTab(page, "dock.ai"));
    const box = panel(page);
    await expect(box.locator("[data-finding]")).toHaveCount(1);
    await expect(box).not.toContainText(cs("ck.notIndependent"));
    await expect(page.locator("aside [data-testid=history-event]").filter({ hasText: cs("ck.mode.subagent") })).toHaveCount(2);
    expect(app.errors).toEqual([]);
  });
});
