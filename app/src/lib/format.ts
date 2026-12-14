import { numberLocale, t } from "./i18n.svelte";
import { unsignedZero } from "./numeric.svelte";

// A value that rounds to zero is zero: a roof an object took away completely
// has an area a hair below zero, which Intl prints as "-0,00" (audit HUNTC-004).
const fmt = (v: number) => unsignedZero(new Intl.NumberFormat(numberLocale(), { minimumFractionDigits: 2, maximumFractionDigits: 2 }), round2(v));

/**
 * `v` to two decimals as the core rounds its figures for the CLI, MCP and
 * the export list (`(v * 100).round() / 100` on the binary value, halves
 * away from zero): Intl rounds the shortest decimal form, so 1.005
 * (1.00499… in binary) showed 1,01 against the core's 1.0 (MATH-005 r1).
 */
export function round2(v: number): number {
  return roundTo(v, 2);
}

/**
 * `v` to `d` decimals by the core's rule (see `round2`), so every figure the
 * UI shows with fixed decimals agrees with the CLI, MCP and the export list
 * at halves (review r1 CODE-001). A value too large for the scaling to stay
 * exact is left as it is.
 */
export function roundTo(v: number, d: number): number {
  if (!Number.isFinite(v)) return v;
  const k = 10 ** d;
  const scaled = Math.abs(v) * k;
  if (!(scaled < 2 ** 52)) return v;
  return (Math.sign(v) * Math.round(scaled)) / k;
}

/**
 * Whether `v` shows as more than zero at `d` digits: a deduction that rounds
 * to zero (a sliver a join cut off) is left out of the breakdown instead of
 * reading "− 0,000 m²" (audit r3 UX-203).
 */
export function shownAboveZero(v: number, d: number): boolean {
  return roundTo(v, d) > 0;
}

export const m = (v: number) => `${fmt(v)} m`;
export const m2 = (v: number) => `${fmt(v)} m²`;
export const num = fmt;

/**
 * An intermediate value of a calculation shown for checking: at most `max`
 * decimals with trailing zeros cut (but at least `min`), so the core's
 * single-precision noise (58.499997 for 13 × 4.5) reads as 58,50 (UX-014).
 */
export function plain(v: number, locale: string, max = 4, min = 2): string {
  // unsignedZero formats the value it is given: rounded first, as the core rounds (UI-101).
  return unsignedZero(new Intl.NumberFormat(locale, { minimumFractionDigits: Math.min(min, max), maximumFractionDigits: max, useGrouping: false }), roundTo(v, max));
}

export function relativeTime(ms: number): string {
  const min = Math.round((Date.now() - ms) / 60000);
  if (min < 1) return t("time.now");
  if (min < 60) return t("time.min", { n: min });
  const h = Math.round(min / 60);
  if (h < 24) return t("time.h", { n: h });
  return new Date(ms).toLocaleDateString(numberLocale(), { day: "numeric", month: "short", year: "numeric" });
}

/** What the library knows of a job's roof figures. */
export interface CardFigures {
  roof_area: number;
  parts?: number;
  figures_pending?: boolean;
  /** Buildings the core gave no roof for. */
  parts_failed?: number;
  /** Too complex to calculate: no figures (ARCH-102). */
  too_complex?: boolean;
  /** Hand-drawn faces: a roof even when every building is without one (ERR-202). */
  faces?: number;
  /** Outside the limits: nothing calculated, faces neither (TEST-301). */
  refused?: boolean;
  /** Towers left out of the figures for their input: a roof of their own is missing (owner decision 7, round 22). */
  towers_failed?: number;
}

/**
 * The state of a library card's figures: still being calculated, not
 * calculated (the core gave no roof), partly calculated (some buildings
 * have no roof, the area leaves them out) or complete (ERRU-005).
 */
export function cardRoof(p: CardFigures): "pending" | "none" | "partial" | "ok" {
  if (p.figures_pending) return "pending";
  // Nothing was calculated, hand-drawn faces neither (TEST-301).
  if (p.too_complex || p.refused) return "none";
  const failed = p.parts_failed ?? 0;
  if (failed <= 0) return (p.towers_failed ?? 0) > 0 ? "partial" : "ok";
  return failed >= (p.parts ?? failed) && !(p.faces ?? 0) ? "none" : "partial";
}

/** The area on a library card: "…" while the roof is still being calculated, "—" when the core gave none. */
export function cardArea(p: CardFigures): string {
  const state = cardRoof(p);
  return state === "pending" ? "…" : state === "none" || noBuilding(p) ? "—" : m2(p.roof_area);
}

/** A job with no building and no area (no hand-drawn face either): nothing to show as 0,00 m² (UX-111). */
function noBuilding(p: CardFigures): boolean {
  return p.parts === 0 && !(p.faces ?? 0) && Math.abs(p.roof_area) < 0.005;
}

/** Why a card's area is not the whole roof, for its tooltip and the status mark; undefined when it is. */
export function cardAreaNote(p: CardFigures): string | undefined {
  const state = cardRoof(p);
  if (state === "pending") return t("lib.areaPending");
  if (state === "none") return p.too_complex ? t("err.too_complex") : t("res.notCalculated");
  if (noBuilding(p)) return t("res.empty");
  if (state === "partial" && (p.parts_failed ?? 0) <= 0) return t("lib.areaTowerPartial", { n: p.towers_failed ?? 0 });
  if (state === "partial") return t("lib.areaPartial", { n: p.parts_failed ?? 0, of: p.parts ?? 0 });
  return undefined;
}

/** Delay before listing the library again while a card waits for its figures, ms; null to stop asking. */
export function pendingRetryMs(pending: boolean, tries: number): number | null {
  if (!pending || tries >= 8) return null;
  return Math.min(1000 * 2 ** tries, 30000);
}

/** A file size in the given locale's number format: "512 B", "152 kB", "1,5 MB" (UI-010). */
export function fileSize(b: number, locale: string = numberLocale()): string {
  const f = (v: number, d: number) => unsignedZero(new Intl.NumberFormat(locale, { maximumFractionDigits: d, minimumFractionDigits: d }), v);
  if (!Number.isFinite(b) || b < 0) return "—";
  if (b < 1024) return `${f(b, 0)} B`;
  if (b < 1048576) return `${f(b / 1024, 0)} kB`;
  return `${f(b / 1048576, 1)} MB`;
}
