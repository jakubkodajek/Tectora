// What Connect AI's row shows for an app (AiConnect.svelte): the button's
// label and weight, the checker line's mark, and whether the checker file
// is one Tectora keeps (with its path and the next step). Kept here so a
// table test covers every entry state x checker state (aiconnect.test.ts).
import type { AiAssistant, AiAssistantId, AiConnected } from "./types";

/** The row button's label key. */
export type ConnectLabel = "conn.connect" | "conn.reconnect" | "conn.fix";

/** The entry is there, but Tectora's checker agent is missing or from another version: the row's button is the primary Fix (ADR 0012). */
export function checkerToFix(app: AiAssistant): boolean {
  return app.state === "connected" && (app.checker?.state === "missing" || app.checker?.state === "outdated");
}

/** The row's button: Fix for an outdated entry or a checker to fix, Connect again for a connected app, else Connect; primary unless all is in place. */
export function connectButton(app: AiAssistant): { label: ConnectLabel; primary: boolean } {
  const fix = app.state === "outdated" || checkerToFix(app);
  return {
    label: fix ? "conn.fix" : app.state === "connected" ? "conn.reconnect" : "conn.connect",
    primary: app.state !== "connected" || fix,
  };
}

/** The checker line's mark: `ok` when installed, `bad` when it needs Connect to fix it (outdated, or missing on a row that asks to Fix), else neutral. */
export function checkerMark(app: AiAssistant): "ok" | "bad" | "none" {
  const s = app.checker?.state;
  if (s === "current") return "ok";
  if (s === "outdated") return "bad";
  if (s === "missing" && connectButton(app).label === "conn.fix") return "bad";
  return "none";
}

/** A checker file Tectora leaves as it is (the user's own, or one it cannot read): the line shows its path and how to get Tectora's. */
export function checkerKept(app: AiAssistant): boolean {
  return app.checker?.state === "foreign" || app.checker?.state === "unreadable";
}

/** What the row shows after Connect answered `r` for `id`: the restart hint, and the checker file's failure beside it when there is one. */
export function afterConnect(id: AiAssistantId, r: AiConnected | null | undefined): {
  done: AiAssistantId;
  agentFailed: { id: AiAssistantId; file: string; detail: string } | null;
} {
  const p = r?.checker_problem;
  return { done: id, agentFailed: p ? { id, file: p.file, detail: p.detail } : null };
}
