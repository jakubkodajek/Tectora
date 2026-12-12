// Report a bug (plan-delivery D14, ADR 0008): the colleague presses the
// button, types a few words and presses Send. The report goes to the relay
// (a Node `http` server in the test, `relay` in fixtures.ts, answering
// POST -> 302 -> GET like Apps Script); offline it waits in the outbox, a
// small indicator counts the waiting reports, and Send now delivers them.
// Waits are on the toast, the fixture's upload promise and the indicator; no
// sleeps. (The reports-folder tests of the first version went with the
// setting, ADR 0008.)
import fs from "node:fs";
import path from "node:path";
import { openEditor } from "./editor";
import { createExample, expect, loadProject, bridge, scratchFile, test, type App } from "./fixtures";
import type { Locator, Page } from "@playwright/test";
import { cs, tr } from "./i18n";
import { CONFIG_DIR } from "./env";

/** The outbox the bridge and the MCP server share (a `.lock` there is a running upload). */
const reportsOutbox = () => path.join(CONFIG_DIR, "reports", "outbox");

const CUSTOMER = "Jan Novák-ZQX";
const ADDRESS = "Polní-ZQX 5, Zlín";

/** A job with a customer and an address, opened in the editor. */
async function jobWithCustomer(app: App, name: string) {
  const id = await createExample("hip", name);
  const p = await loadProject(id);
  p.job = { ...p.job, customer: CUSTOMER, address: ADDRESS };
  await bridge("save_project", { id, project: p });
  await app.open();
  await openEditor(app, name);
  return id;
}

const openDialog = async (page: Page) => {
  await page.getByRole("button", { name: cs("report.button") }).click();
  const dlg = page.getByRole("dialog", { name: cs("report.title") });
  await expect(dlg).toBeVisible();
  return dlg;
};

const sendButton = (dlg: Locator) => dlg.getByRole("button", { name: cs("report.send"), exact: true });

const indicator = (page: Page, count: number) => page.getByRole("button", { name: cs("report.outbox.count", { count }) });
/** The count while every report it counts is being sent (UI-303). */
const sendingIndicator = (page: Page, count: number) => page.getByRole("button", { name: cs("report.outbox.countSending", { count }) });

const reportJson = (u: { zip: Map<string, Buffer> }) => JSON.parse(u.zip.get("report.json")!.toString("utf8"));

test.describe("report a bug", () => {
  test("Send files the report with the relay, without the customer in the issue data, and an AI client sees it as sent", async ({ app, page, mcp, relay }) => {
    await jobWithCustomer(app, "Valba chyba");
    const dlg = await openDialog(page);
    await expect(dlg).toContainText(cs("report.sendInfo"));
    // Round 22 (owner decision 3): the customer only when ticked, as over MCP.
    await expect(dlg.getByRole("checkbox", { name: new RegExp(cs("report.inc.customer")) })).not.toBeChecked();
    await dlg.getByLabel(cs("report.what")).fill("Valba se po posunu stěny zlomila");
    const upload = relay.nextUpload();
    await sendButton(dlg).click();

    const u = await upload;
    await expect(page.getByRole("status").filter({ hasText: cs("report.sent") })).toBeVisible();
    await expect(dlg).toHaveCount(0);
    expect(u.body.file_name).toMatch(/^tectora-report-\d{8}-\d{6}-valba-chyba\.zip$/);
    expect(u.body.id).toMatch(/^[0-9a-f]{32}$/);
    expect(reportJson(u).description).toBe("Valba se po posunu stěny zlomila");
    expect(reportJson(u).source).toBe("app");
    // The issue data holds no customer name or address; the ZIP may.
    const meta = JSON.stringify(u.body.meta);
    expect(meta).not.toContain(CUSTOMER);
    expect(meta).not.toContain(ADDRESS);
    expect(u.body.meta.source).toBe("app");
    expect(u.body.meta.description).toBe("Valba se po posunu stěny zlomila");
    // No issue link is shown to the colleague.
    await expect(page.locator(".stack .toast").filter({ hasText: /github|issues\// })).toHaveCount(0);
    // Nothing waits.
    await expect(indicator(page, 1)).toHaveCount(0);

    const listed = await mcp.call("list_bug_reports", {});
    const mine = listed.reports.find((r: any) => r.file_name === u.body.file_name);
    expect(mine, JSON.stringify(listed)).toBeTruthy();
    expect(mine.state).toBe("sent");
  });

  test("offline the report waits, the indicator counts it, and Send now delivers it", async ({ app, page, relay }) => {
    await jobWithCustomer(app, "Bez site");
    await relay.refuse();
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("Napsáno bez připojení");
    await sendButton(dlg).click();

    await expect(page.getByRole("status").filter({ hasText: cs("report.queued") })).toBeVisible();
    await expect(dlg).toHaveCount(0);
    await expect(indicator(page, 1)).toBeVisible();
    // The draft was cleared: the report is safe in the outbox.
    const again = await openDialog(page);
    await expect(again.getByLabel(cs("report.what"))).toHaveValue("");
    await page.keyboard.press("Escape");
    await expect(again).toHaveCount(0);

    // The list names the waiting report and why.
    await indicator(page, 1).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") }).or(page.getByRole("region", { name: cs("report.outbox.title") }));
    await expect(list).toContainText(cs("report.state.waiting"));
    await expect(list).toContainText("offline");

    await relay.accept();
    const upload = relay.nextUpload();
    await list.getByRole("button", { name: cs("report.outbox.sendNow") }).click();
    const u = await upload;
    expect(reportJson(u).description).toBe("Napsáno bez připojení");
    await expect(page.getByRole("button", { name: cs("report.outbox.count", { count: 1 }) })).toHaveCount(0);
  });

  test("a waiting report can be discarded after asking, and the indicator goes", async ({ app, page, relay }) => {
    await jobWithCustomer(app, "Zahodit");
    await relay.refuse();
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("zahodit");
    await sendButton(dlg).click();
    await expect(indicator(page, 1)).toBeVisible();
    await indicator(page, 1).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") }).or(page.getByRole("region", { name: cs("report.outbox.title") }));
    // No: nothing happens.
    await app.answerConfirm(false);
    await list.getByRole("button", { name: cs("report.outbox.discard") }).click();
    await expect.poll(async () => (await app.dialogs()).filter((d) => d.message === cs("report.outbox.discardAsk")).length).toBe(1);
    await expect(indicator(page, 1)).toBeVisible();
    // Yes: the row and the indicator go.
    await app.answerConfirm(true);
    await list.getByRole("button", { name: cs("report.outbox.discard") }).click();
    await expect(indicator(page, 1)).toHaveCount(0);
  });

  // ERR-2101 (round 22): this test asserted the old behaviour (the dialog
  // stayed locked while the relay answered, up to 3 minutes). The dialog now
  // closes as soon as the report is queued; the send goes on behind it and
  // its outcome comes as a toast.
  test("a relay that does not answer never holds the dialog: it closes at once and the outcome comes later (ERR-2101)", async ({ app, page, relay }) => {
    await jobWithCustomer(app, "Odesilani");
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("pomalé odeslání");
    relay.hold();
    const upload = relay.nextUpload();
    await sendButton(dlg).click();
    // The relay has not answered (it is held), and the dialog is gone.
    await expect(dlg).toHaveCount(0);
    const running = page.getByRole("status").filter({ hasText: cs("report.sendingBackground") });
    await expect(running).toBeVisible();
    // The owner asked to see that it is on its way: a running line in the toast and on the report button.
    await expect(running).toContainText(cs("report.sending"));
    await expect(running.getByRole("progressbar")).toBeVisible();
    const button = page.getByRole("button", { name: cs("report.button") });
    await expect(button).toHaveAttribute("aria-busy", "true");
    // The count says the report is being sent, not that it waits (UI-303).
    await expect(sendingIndicator(page, 1)).toBeVisible();
    await expect(indicator(page, 1)).toHaveCount(0);
    // The running line sits inside the pill, clear of its rounded ends (UI-304).
    const pill = (await button.boundingBox())!;
    const line = (await button.locator(".run").boundingBox())!;
    expect(line.x).toBeGreaterThanOrEqual(pill.x + pill.height / 2 - 8);
    expect(line.x + line.width).toBeLessThanOrEqual(pill.x + pill.width - pill.height / 2 + 8);
    expect(line.y + line.height).toBeLessThanOrEqual(pill.y + pill.height - 3);
    expect(line.width).toBeGreaterThan(0);
    // The app is usable: another dialog opens and closes with Escape.
    const again = await openDialog(page);
    await expect(again.getByLabel(cs("report.what"))).toHaveValue("");
    await page.keyboard.press("Escape");
    await expect(again).toHaveCount(0);
    relay.release();
    const u = await upload;
    expect(reportJson(u).description).toBe("pomalé odeslání");
    // The outcome takes the running toast's place: sent, no running line left anywhere.
    await expect(page.getByRole("status").filter({ hasText: cs("report.sent") })).toBeVisible();
    await expect(page.getByRole("progressbar")).toHaveCount(0);
    await expect(running).toHaveCount(0);
    await expect(button).not.toHaveAttribute("aria-busy", "true");
    await expect(indicator(page, 1)).toHaveCount(0);
  });

  // report-send-fixes BUG-3: the list says which report is being uploaded
  // right now (the core's live claim), with a running line, and offers no
  // Discard for it; once the relay answers the row is gone.
  test("while the relay holds an upload, its row in the list says it is being sent", async ({ app, page, relay }) => {
    await jobWithCustomer(app, "Odesilani radek");
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("řádek se odesílá");
    relay.hold();
    const upload = relay.nextUpload();
    await sendButton(dlg).click();
    await expect(dlg).toHaveCount(0);
    await sendingIndicator(page, 1).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") });
    const state = list.getByTestId("report-row-sending");
    await expect(state).toHaveText(cs("report.state.sending"));
    await expect(list.getByRole("progressbar", { name: cs("report.state.sending") })).toBeVisible();
    await expect(list.getByRole("button", { name: cs("report.outbox.discard") })).toHaveAttribute("aria-disabled", "true");
    await expect(page.getByRole("button", { name: cs("report.button") })).toHaveAttribute("aria-busy", "true");
    // The only report is on its way: no Send now to press into a `busy` error (UI-301).
    await expect(list.getByRole("button", { name: cs("report.outbox.sendNow") })).toHaveCount(0);
    relay.release();
    await upload;
    await expect(list).toHaveCount(0);
    await expect(page.getByRole("progressbar")).toHaveCount(0);
  });

  test("every checkbox decides what the report contains", async ({ app, page, relay }) => {
    const id = await jobWithCustomer(app, "Zaskrtavatka");
    const dlg = await openDialog(page);
    const box = (key: string) => dlg.getByRole("checkbox", { name: new RegExp(cs(key).replace(/[.*+?^${}()|[\]\\]/g, "\\$&").slice(0, 18)) });
    for (const key of ["report.inc.customer", "report.inc.history", "report.inc.snapshot", "report.inc.log"]) await box(key).uncheck();
    const upload = relay.nextUpload();
    await sendButton(dlg).click();
    const u = await upload;
    const r = reportJson(u);
    expect(r.job.id).toBe(id);
    expect(r.included).toMatchObject({ job: true, customer: false, history: false, snapshot: false, log: false });
    expect(r.job.anonymized).toBe(true);
    expect(r.actions).toEqual([]);
    expect(r.notices).toEqual([]);
    const names = [...u.zip.keys()];
    expect(names.filter((n) => n.startsWith("logs/") || n.startsWith("snapshot/") || n === "job/history.jsonl")).toEqual([]);
    expect(names).toContain("job/project.tectora");
    expect(u.zip.get("job/project.tectora")!.toString("utf8")).not.toContain(CUSTOMER);
    expect(JSON.stringify(u.body.meta)).not.toContain("Zaskrtavatka");
  });

  test("the optional name is sent when filled and remembered on this computer", async ({ app, page, relay }) => {
    await jobWithCustomer(app, "Jmeno");
    let dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.yourName")).fill("Petr");
    let upload = relay.nextUpload();
    await sendButton(dlg).click();
    // Round 22 (ARCH-2101, owner decision 2): the name is in the ZIP, never in the issue data.
    const first = await upload;
    expect(reportJson(first).reporter_name).toBe("Petr");
    expect(JSON.stringify(first.body.meta)).not.toContain("Petr");
    await expect(dlg).toHaveCount(0);
    dlg = await openDialog(page);
    await expect(dlg.getByLabel(cs("report.yourName"))).toHaveValue("Petr");
    await dlg.getByLabel(cs("report.yourName")).fill("");
    upload = relay.nextUpload();
    await sendButton(dlg).click();
    expect(reportJson(await upload).reporter_name ?? null).toBeNull();
  });

  test("closing the dialog keeps what was typed", async ({ app, page }) => {
    await createExample("hip", "Koncept");
    await app.open();
    await openEditor(app, "Koncept");
    const button = page.getByRole("button", { name: cs("report.button") });
    await button.click();
    const dlg = page.getByRole("dialog", { name: cs("report.title") });
    await dlg.getByLabel(cs("report.what")).fill("Dlouhý popis, který nesmí zmizet");
    await page.keyboard.press("Escape");
    await expect(dlg).toHaveCount(0);
    await button.click();
    await expect(page.getByRole("dialog", { name: cs("report.title") }).getByLabel(cs("report.what"))).toHaveValue("Dlouhý popis, který nesmí zmizet");
  });

  test("Save as still writes a file and tells the user to pass it on", async ({ app, page }) => {
    await createExample("hip", "Ulozit");
    await app.open();
    await openEditor(app, "Ulozit");
    const own = path.join(path.dirname(scratchFile("x", "")), "Vlastní hlášení.zip");
    const dlg = await openDialog(page);
    await app.answerFileDialog(own);
    await dlg.getByRole("button", { name: cs("report.saveAs") }).click();
    await expect.poll(() => fs.existsSync(own)).toBe(true);
    const done = page.getByRole("status").filter({ hasText: cs("report.done") });
    await expect(done).toContainText(cs("report.passOn"));
    await expect(done.getByRole("button", { name: cs("report.show") })).toBeVisible();
    await expect(indicator(page, 1)).toHaveCount(0);
  });

  test("from the library: a hint to open the job first, no picture box, no folder anywhere", async ({ app, page }) => {
    await createExample("hip", "Knihovna");
    await app.open();
    const dlg = await openDialog(page);
    await expect(dlg).toContainText(cs("report.noJob"));
    await expect(dlg).toContainText(cs("report.libraryHint"));
    await expect(dlg).toContainText(cs("report.sendInfo"));
    await expect(dlg).not.toContainText(/složk/i);
    await expect(dlg.getByRole("checkbox", { name: new RegExp(cs("report.inc.snapshot").slice(0, 12)) })).toHaveCount(0);
    await expect(dlg.getByRole("checkbox", { name: new RegExp(cs("report.inc.log").slice(0, 12)) })).toBeChecked();
    await page.keyboard.press("Escape");
    await expect(dlg).toHaveCount(0);
  });

  // UI-302: in an open job the button takes the pictures before the dialog
  // opens; it keeps the focus meanwhile, so closing the dialog gives it back.
  test("in an open job the focus returns to the report button when the dialog closes (UI-302)", async ({ app, page }) => {
    await jobWithCustomer(app, "Fokus zpet");
    const button = page.getByRole("button", { name: cs("report.button") });
    await button.focus();
    await page.keyboard.press("Enter");
    const dlg = page.getByRole("dialog", { name: cs("report.title") });
    await expect(dlg).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dlg).toHaveCount(0);
    await expect(button).toBeFocused();
    // Cancel gives it back too.
    await page.keyboard.press("Enter");
    await expect(dlg).toBeVisible();
    await dlg.getByRole("button", { name: cs("common.cancel"), exact: true }).click();
    await expect(dlg).toHaveCount(0);
    await expect(button).toBeFocused();
  });

  test("Settings has no reports folder any more", async ({ app, page }) => {
    await app.open();
    await page.getByRole("button", { name: cs("settings.button"), exact: true }).click();
    const settings = page.getByRole("dialog", { name: cs("settings.title") });
    await expect(settings).toBeVisible();
    await expect(settings).not.toContainText(/hlášení chyb/i);
    await expect(settings.locator(".row").filter({ has: page.getByText(/reports/i) })).toHaveCount(0);
  });

  // ---- fix round 2 (target/work/bug-report/fix-r2.md) ----

  test("a report the relay refuses for good is announced as not sent, never as waiting (ERR-001, UI-003)", async ({ app, page, relay }) => {
    await jobWithCustomer(app, "Odmitnuto");
    relay.answer = { ok: false, error: "bad_key" };
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("klíč už neplatí");
    await sendButton(dlg).click();
    const toast = page.locator(".stack .toast").filter({ hasText: cs("report.failed") });
    await expect(toast).toBeVisible();
    await expect(toast).toContainText("bad_key");
    await expect(toast).toContainText(cs("report.err.bad_key"));
    await expect(page.locator(".stack .toast").filter({ hasText: cs("report.queued") })).toHaveCount(0);
    await expect(dlg).toHaveCount(0);
    // The count says that it could not be sent, and the list offers Save as.
    const count = page.getByRole("button", { name: cs("report.outbox.countFailed", { count: 1, failed: 1 }) });
    await expect(count).toBeVisible();
    await count.click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") }).or(page.getByRole("region", { name: cs("report.outbox.title") }));
    await expect(list).toContainText(cs("report.state.failed"));
    await expect(list).toContainText(cs("report.err.bad_key"));
    await expect(list.getByRole("button", { name: cs("report.outbox.saveAs") })).toBeVisible();
  });

  test("Send now says what happened and gives the focus back to the report button (ERR-010, UI-002)", async ({ app, page, relay }) => {
    await jobWithCustomer(app, "Poslat-ted");
    await relay.refuse();
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("poslat teď");
    await sendButton(dlg).click();
    await expect(indicator(page, 1)).toBeVisible();
    await indicator(page, 1).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") }).or(page.getByRole("region", { name: cs("report.outbox.title") }));
    // Offline: the list's footer says nothing could be sent and why (a
    // status line, not a toast over the list's buttons, UI-2202); the list stays.
    await list.getByRole("button", { name: cs("report.outbox.sendNow") }).click();
    await expect(list.getByRole("status").filter({ hasText: cs("report.outbox.sendNowFailed", { code: "offline" }) })).toBeVisible();
    await expect(list).toBeVisible();
    // Back online: sent, the list closes by itself, a toast says so.
    await relay.accept();
    const upload = relay.nextUpload();
    await list.getByRole("button", { name: cs("report.outbox.sendNow") }).click();
    await upload;
    await expect(page.locator(".stack .toast").filter({ hasText: cs("report.outbox.sentNow", { count: 1 }) })).toBeVisible();
    await expect(list).toHaveCount(0);
    await expect(page.getByRole("button", { name: cs("report.button") })).toBeFocused();
  });

  test("a second press on Discard while the question is open asks once and ends without an error (UI-001)", async ({ app, page, relay }) => {
    await jobWithCustomer(app, "Dvakrat");
    await relay.refuse();
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("zahodit dvakrát");
    await sendButton(dlg).click();
    await indicator(page, 1).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") }).or(page.getByRole("region", { name: cs("report.outbox.title") }));
    // The question stays open until the test answers it, as the native one does.
    await page.evaluate(() => {
      const e2e = (window as any).__e2e;
      window.confirm = ((m: unknown) => {
        e2e.dialogs.push({ kind: "confirm", message: String(m) });
        return new Promise<boolean>((r) => (e2e.release = r));
      }) as never;
    });
    const discard = list.getByRole("button", { name: cs("report.outbox.discard") });
    await discard.click();
    await expect.poll(async () => (await app.dialogs()).filter((d) => d.message === cs("report.outbox.discardAsk")).length).toBe(1);
    await discard.click({ force: true });
    await page.evaluate(() => (window as any).__e2e.release(true));
    await expect(indicator(page, 1)).toHaveCount(0);
    expect((await app.dialogs()).filter((d) => d.message === cs("report.outbox.discardAsk"))).toHaveLength(1);
    await expect(page.locator(".stack .toast.error, .stack .toast[data-kind='error']")).toHaveCount(0);
  });

  // ---- round 22 (ARCH-2101, UX-2103, UI-2102) ----

  test("a report an AI prepared waits for the colleague: the live line names it, the list row sends it", async ({ app, page, mcp, relay }) => {
    const id = await createExample("hip", "AI hlaseni");
    await app.open();
    const r = await mcp.call("create_bug_report", { description: "AI-ZQX the gable looks wrong", id, summary: "Report the gable" });
    expect(r.state).toBe("held");
    // The live status says a bug report waits, not an export with no name.
    await expect(page.getByText(cs("ai.live.bug_report"), { exact: false }).first()).toBeVisible();
    await expect(page.getByText(/exportována do\s*$/)).toHaveCount(0);
    // Nothing left the computer by itself.
    const sent = await mcp.call("send_bug_reports", { summary: "Try to send it" });
    expect(sent.held).toBe(1);
    expect(relay.uploads).toHaveLength(0);
    await indicator(page, 1).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") });
    await expect(list).toContainText(cs("report.state.held"));
    await expect(list).toContainText(cs("report.outbox.madeBy", { client: "Claude" }));
    const upload = relay.nextUpload();
    await list.getByRole("button", { name: cs("report.outbox.send"), exact: true }).click();
    const u = await upload;
    expect(reportJson(u).description).toBe("AI-ZQX the gable looks wrong");
    expect(u.body.meta.reporter).toBe("Claude");
    await expect(indicator(page, 1)).toHaveCount(0);
  });

  test("the live line names an AI's bug report in every language", async ({ app, page, mcp }) => {
    await app.open();
    for (const locale of ["cs", "sk", "en", "de"] as const) {
      await page.locator("header label.lang select").selectOption(locale);
      await mcp.call("create_bug_report", { description: `x ${locale}`, summary: "Report it" });
      await expect(page.getByText(tr(locale, "ai.live.bug_report"), { exact: false }).first()).toBeVisible();
    }
  });

  test("the list's buttons are not under a report toast when it opens (UI-2102)", async ({ app, page, relay }) => {
    await page.setViewportSize({ width: 600, height: 420 });
    await jobWithCustomer(app, "Prekryti");
    relay.answer = { ok: false, error: "bad_key" };
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("klíč");
    await sendButton(dlg).click();
    await expect(page.locator(".stack .toast").filter({ hasText: cs("report.failed") })).toBeVisible();
    const count = page.getByRole("button", { name: cs("report.outbox.countFailed", { count: 1, failed: 1 }) });
    await count.click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") });
    await expect(list).toBeVisible();
    await expect(page.locator(".stack .toast").filter({ hasText: cs("report.failed") })).toHaveCount(0);
    // A real click on Discard reaches it: the question is asked.
    await app.answerConfirm(false);
    const discard = list.getByRole("button", { name: cs("report.outbox.discard") });
    const box = (await discard.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expect.poll(async () => (await app.dialogs()).filter((d) => d.message === cs("report.outbox.discardAsk")).length).toBe(1);
  });

  // ---- round 23 (ARCH-2204, owner decision 4, UI-2202, UI-2203, UI-2205) ----

  test("a held AI report shows its description and contents, and Send now leaves it to its row", async ({ app, page, mcp, relay }) => {
    const id = await jobWithCustomer(app, "Obsah AI");
    await relay.refuse();
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("VLASTNI-ZQX moje hlášení");
    await sendButton(dlg).click();
    await expect(indicator(page, 1)).toBeVisible();
    const r = await mcp.call("create_bug_report", { description: "AI-ZQX customer Jan Novák", id, include_customer: true, summary: "Report the area" });
    expect(r.state).toBe("held");
    await indicator(page, 2).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") });
    const held = list.locator("li").filter({ hasText: cs("report.state.held") });
    await expect(held).toContainText(cs("ai.quoted", { s: "AI-ZQX customer Jan Novák" }));
    await expect(held).toContainText(cs("report.outbox.includes", { parts: [cs("report.outbox.inc.job"), cs("report.outbox.inc.customer")].join(", ") }));
    // Send now sends the colleague's own report only.
    await relay.accept();
    const upload = relay.nextUpload();
    await list.getByRole("button", { name: cs("report.outbox.sendNow") }).click();
    expect(reportJson(await upload).description).toBe("VLASTNI-ZQX moje hlášení");
    await expect(list.getByRole("status")).toContainText(cs("report.outbox.sentNow", { count: 1 }));
    await expect(held).toBeVisible();
    expect(relay.uploads).toHaveLength(1);
    // Only the held row's own Send is left; Send now is gone.
    await expect(list.getByRole("button", { name: cs("report.outbox.sendNow") })).toHaveCount(0);
    await expect(held.getByRole("button", { name: cs("report.outbox.send"), exact: true })).toBeVisible();
  });

  test("a held AI report's long description reads as cut, and its row opens the whole of it before Send (r24 ARCH-2302)", async ({ app, page, mcp, relay }) => {
    const id = await jobWithCustomer(app, "Dlouhý popis");
    await relay.refuse();
    const start = "The roof area on the south side looks about two square metres too small compared with the drawing; please check it.";
    const tail = "TAIL-ZQX the rest the colleague must read.";
    const r = await mcp.call("create_bug_report", { description: `${start} ${tail}`, id, include_customer: false, summary: "Report the area" });
    expect(r.state).toBe("held");
    await indicator(page, 1).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") });
    const held = list.locator("li").filter({ hasText: cs("report.state.held") });
    // The start ends in "…": it does not look whole.
    await expect(held.locator("p.desc")).toContainText("…");
    await expect(held).not.toContainText("TAIL-ZQX");
    const toggle = held.getByRole("button", { name: cs("report.outbox.descriptionAll") });
    await toggle.click();
    await expect(held.getByTestId("report-desc-full")).toContainText(tail);
    await expect(held.getByRole("button", { name: cs("report.outbox.descriptionLess") })).toHaveAttribute("aria-expanded", "true");
    // Send is still the row's own.
    await expect(held.getByRole("button", { name: cs("report.outbox.send"), exact: true })).toBeVisible();
    expect(app.errors).toEqual([]);
  });

  test("the AI's notice in the library carries its whole text and opens the report list (UI-2203)", async ({ app, page, mcp }) => {
    await app.open();
    await mcp.call("create_bug_report", { description: "pill", summary: "Report it" });
    const pill = page.locator("button.ai-btn");
    await expect(pill).toHaveAttribute("title", new RegExp(cs("ai.live.bug_report")));
    await pill.click();
    await expect(page.getByRole("dialog", { name: cs("report.outbox.title") })).toBeVisible();
    await expect(page.getByRole("dialog", { name: cs("conn.title") })).toHaveCount(0);
  });

  test("at 600x420 Send now twice: its outcome is in the list and nothing covers the button (UI-2202)", async ({ app, page, relay }) => {
    await page.setViewportSize({ width: 600, height: 420 });
    await jobWithCustomer(app, "Dvakrat poslat");
    await relay.refuse();
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("dvakrát");
    await sendButton(dlg).click();
    await expect(indicator(page, 1)).toBeVisible();
    await indicator(page, 1).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") });
    const sendNow = list.getByRole("button", { name: cs("report.outbox.sendNow") });
    const status = list.getByRole("status");
    for (let n = 0; n < 2; n++) {
      await expect(sendNow).not.toHaveAttribute("aria-busy", "true");
      const box = (await sendNow.boundingBox())!;
      const x = box.x + box.width / 2;
      const y = box.y + box.height / 2;
      const hit = await page.evaluate(([px, py]) => document.elementFromPoint(px, py)?.closest("button")?.textContent ?? null, [x, y]);
      expect(hit, `try ${n + 1}`).toContain(cs("report.outbox.sendNow"));
      await page.mouse.click(x, y);
      await expect(status).toContainText(cs("report.outbox.sendNowFailed", { code: "offline" }));
    }
    await expect(page.locator(".stack .toast").filter({ hasText: cs("report.outbox.sendNowFailed", { code: "offline" }) })).toHaveCount(0);
  });

  test("Discard the AI's reports asks once and removes them all", async ({ app, page, mcp }) => {
    await app.open();
    for (const n of [1, 2]) await mcp.call("create_bug_report", { description: `discard ${n}`, summary: "Report it" });
    await indicator(page, 2).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") });
    await app.answerConfirm(true);
    await list.getByRole("button", { name: cs("report.outbox.discardAi") }).click();
    await expect(indicator(page, 2)).toHaveCount(0);
    await expect(list).toHaveCount(0);
    expect((await app.dialogs()).filter((d) => d.message === cs("report.outbox.discardAiAsk", { count: 2 }))).toHaveLength(1);
  });

  test("after a row's Send the focus goes to the next row, and one row's failure is told in the singular (UI-2205)", async ({ app, page, mcp, relay }) => {
    await app.open();
    for (const n of [1, 2]) await mcp.call("create_bug_report", { description: `focus ${n}`, summary: "Report it" });
    await indicator(page, 2).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") });
    const upload = relay.nextUpload();
    await list.locator("li").first().getByRole("button", { name: cs("report.outbox.send"), exact: true }).click();
    await upload;
    await expect(list.locator("li")).toHaveCount(1);
    const next = list.locator("li").first().getByRole("button", { name: cs("report.outbox.send"), exact: true });
    await expect(next).toBeFocused();
    // The last one fails: told for one report, in the list's footer.
    relay.answer = { ok: false, error: "server" };
    await page.keyboard.press("Enter");
    await expect(list.getByRole("status")).toContainText(cs("report.outbox.sendOneFailed", { code: "server" }));
  });

  // ---- review 2026-12-12-e839d81 (TEST-003, TEST-004, TEST-010, ARCH-002) ----

  test("an upload another program runs shows when the list opens, its row's Discard does nothing, and the row goes when it is sent", async ({ app, page, mcp, relay }) => {
    await jobWithCustomer(app, "Jiny program");
    await relay.refuse();
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("posílá jiný program");
    await sendButton(dlg).click();
    await expect(indicator(page, 1)).toBeVisible();
    // The MCP server uploads it; the app is told nothing of that upload.
    await relay.accept();
    relay.hold();
    const upload = relay.nextUpload();
    const sending = mcp.call("send_bug_reports", { summary: "Send the waiting report" });
    await expect.poll(() => fs.readdirSync(reportsOutbox()).some((n) => n.endsWith(".lock"))).toBe(true);
    // Opening the list reads the queue (ARCH-002): the row says it is being
    // sent (the count's label may already say so, from an earlier read).
    await page.locator("button.count").click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") });
    await expect(list.getByTestId("report-row-sending")).toHaveText(cs("report.state.sending"));
    // The button's line runs for an upload this window did not start (TEST-010).
    const button = page.getByRole("button", { name: cs("report.button") });
    await expect(button).toHaveAttribute("aria-busy", "true");
    await expect(button.locator(".run")).toBeVisible();
    await expect(list.getByRole("button", { name: cs("report.outbox.sendNow") })).toHaveCount(0);
    // The real mouse on the inert Discard asks nothing and removes nothing (TEST-003).
    const discard = list.getByRole("button", { name: cs("report.outbox.discard") });
    await expect(discard).toHaveAttribute("aria-disabled", "true");
    const box = (await discard.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expect(list.locator("li")).toHaveCount(1);
    expect((await app.dialogs()).filter((d) => d.message === cs("report.outbox.discardAsk"))).toHaveLength(0);
    relay.release();
    await upload;
    expect((await sending).sent).toBe(1);
    // Read again while the row said "being sent": it goes, the list closes.
    await expect(list).toHaveCount(0);
    await expect(button).not.toHaveAttribute("aria-busy", "true");
    expect(relay.uploads).toHaveLength(1);
    await expect(page.locator(".stack .toast").filter({ hasText: cs("report.err.busy") })).toHaveCount(0);
  });

  test("a held report's Send pressed again while it is being sent sends it once (TEST-003)", async ({ app, page, mcp, relay }) => {
    await app.open();
    await mcp.call("create_bug_report", { description: "twice", summary: "Report it" });
    await indicator(page, 1).click();
    const list = page.getByRole("dialog", { name: cs("report.outbox.title") });
    relay.hold();
    const upload = relay.nextUpload();
    const send = list.getByRole("button", { name: cs("report.outbox.send"), exact: true });
    await send.click();
    await expect(list.getByTestId("report-row-sending")).toBeVisible();
    await expect(send).toHaveAttribute("aria-disabled", "true");
    const box = (await send.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    relay.release();
    await upload;
    await expect(list).toHaveCount(0);
    expect(relay.uploads).toHaveLength(1);
    await expect(page.locator(".stack .toast").filter({ hasText: cs("report.err.busy") })).toHaveCount(0);
    await expect(page.locator(".stack .toast").filter({ hasText: cs("report.failed") })).toHaveCount(0);
  });

  test("the sending toast tells the size, stays while the relay holds, and the sent toast tells the seconds (TEST-004)", async ({ app, page, relay }) => {
    await page.clock.install();
    await jobWithCustomer(app, "Velikost");
    const dlg = await openDialog(page);
    await dlg.getByLabel(cs("report.what")).fill("velikost a čas");
    relay.hold();
    const upload = relay.nextUpload();
    await sendButton(dlg).click();
    const running = page.getByRole("status").filter({ hasText: cs("report.sendingBackground") });
    await expect(running).toBeVisible();
    await expect(running).toContainText(/\d+(,\d+)?\s(B|kB|MB)/);
    // Longer than any toast's lifetime: the sending toast is sticky.
    await page.clock.fastForward(30_000);
    await expect(running).toBeVisible();
    await expect(running.getByRole("progressbar")).toBeVisible();
    relay.release();
    await upload;
    const sent = page.getByRole("status").filter({ hasText: cs("report.sent") });
    await expect(sent).toBeVisible();
    await expect(sent).toContainText(/\d+ s/);
    await expect(sent).toContainText(/\d+(,\d+)?\s(B|kB|MB)/);
  });

  test("two quick presses on the report button open one dialog (TEST-010)", async ({ app, page }) => {
    await jobWithCustomer(app, "Dva stisky");
    const button = page.getByRole("button", { name: cs("report.button") });
    await button.focus();
    await page.keyboard.press("Enter");
    await page.keyboard.press("Enter");
    const dlg = page.getByRole("dialog", { name: cs("report.title") });
    await expect(dlg).toBeVisible();
    await expect(dlg).toHaveCount(1);
    await page.keyboard.press("Escape");
    await expect(dlg).toHaveCount(0);
  });
});
