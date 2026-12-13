// The bounds of the roof values a person types, one set for every place
// that takes them (New job form, draw bar presets, wall bar), so a typo such
// as 50 m of overhang is refused the same way everywhere (review UX-001).
// Plausibility bounds of the UI, narrower than what the core takes
// (`model::MAX_ABS_VALUE`); the core keeps its own checks.

import { formatNumber } from "./numeric.svelte";
import { numberLocale, t } from "./i18n.svelte";

export interface Bounds {
  min: number;
  max: number;
}

/** Pitch of an eave plane, degrees: the core calculates no roof under 2° (`model::MIN_PITCH_DEG`, UI-010); 90° is a gable. */
export const PITCH: Bounds = { min: 2, max: 89.9 };
/** Overhang, m. */
export const OVERHANG: Bounds = { min: 0, max: 20 };
/** Eave height of the presets and the New job form, m: the core takes no eave below 0 (`model/problems.rs`, settings `RoofDefaults::EAVE`, UI-003). */
export const EAVE_HEIGHT: Bounds = { min: 0, max: 1000 };
/** Default pitch for new roofs (draw bar presets), degrees: the settings' range (`RoofDefaults::PITCH`, UX-004). */
export const PRESET_PITCH: Bounds = { min: 2, max: 89 };
/** Building height, eave height, pitch-break and half-hip heights of a wall, m. */
export const WALL_HEIGHT: Bounds = { min: 0, max: 1000 };

/** How far above the eave a pitch break or half-hip must lie, m: closer counts as at the eave and is refused (core `edit::wallrules::AT_EAVE`, review r2 UX-104). */
export const AT_EAVE = 0.025;

/**
 * The lowest pitch-break or half-hip height above an eave at `eave` m that
 * the core takes: AT_EAVE above it, up to the next mm, so the minimum the
 * field names is a value it and the core accept (6,15 + 0,025 was 6,17499…
 * in binary and refused 6,175; code review CODE-002).
 */
export function levelFloor(eave: number): number {
  return Math.ceil((eave + AT_EAVE) * 1000 - 1e-6) / 1000;
}

/** Copies one transform adds, as the core takes them (`edit::transform::MAX_COPIES`). */
export const COPIES: Bounds = { min: 0, max: 50 };
/** A mirror adds at most one copy (a second mirror image is the part itself). */
export const MIRROR_COPIES: Bounds = { min: 0, max: 1 };

/** The bounds of the transform dialog's "Number of copies" field for a mode (review UI-009). */
export function copiesBounds(mode: string): Bounds {
  return mode === "mirror" ? MIRROR_COPIES : COPIES;
}

/**
 * True when `v` lies in `b`; otherwise the field's refusal ("Allowed range
 * 0 to 20"), the same sentence `numeric` shows for its own bounds.
 */
export function within(v: number, b: Bounds): true | string {
  if (Number.isFinite(v) && v >= b.min && v <= b.max) return true;
  const f = (x: number) => formatNumber(x, numberLocale());
  return t("num.range", { min: f(b.min), max: f(b.max) });
}
