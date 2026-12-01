<script lang="ts" module>
  export type PlaceKey = "eave" | "left" | "right";
</script>

<script lang="ts">
  // Where the selected dormer, chimney, roof window or opening sits on its
  // roof face: from the eave along the slope and from both side edges. The
  // values come from the core (edit::position) and typing one moves the
  // object there (Tauri place_item, MCP place_item).
  import { t } from "../i18n/index.svelte";
  import { numeric } from "./numeric.svelte";
  import type { Placement } from "../core/types";

  let {
    placement,
    onplace,
    width = 108,
    item = "",
    onactive,
    grouped = true,
    accepted,
  }: {
    placement: Placement | null;
    /** One distance typed: the others are null (kept). */
    onplace: (fromEave: number | null, fromLeft: number | null, fromRight: number | null) => unknown;
    /** Field width, px. */
    width?: number;
    /** The object the distances are of: a field reused for the next one forgets the one before (UI-403). */
    item?: string;
    /** The distance whose field has the focus, or null: the sketch draws that line solid. */
    onactive?: (key: PlaceKey | null) => void;
    /** Its own named group; false where a captioned group around it already names it. */
    grouped?: boolean;
    /** Changes whenever an edit of the object was accepted: a refused distance is not marked any longer then (UI-004). */
    accepted?: string;
  } = $props();

  const focus = (key: PlaceKey) => ({ onfocusin: () => onactive?.(key), onfocusout: () => onactive?.(null) });
</script>

{#if placement}
  <div class="place" role={grouped ? "group" : undefined} aria-label={grouped ? t("place.title") : undefined} data-testid="place-fields" style="--fw: {width}px">
    <label title={t("place.fromEaveHint")} {...focus("eave")}>
      <span>{t("place.fromEave")}</span>
      <div class="unit"><input type="text" data-testid="place-eave" use:numeric={{ key: item, accepted, value: placement.from_eave, digits: 3, step: 0.05, min: 0, max: 500, onchange: (v) => onplace(v, null, null) }} /><em>m</em></div>
    </label>
    <label title={t("place.fromLeftHint")} {...focus("left")}>
      <span>{t("place.fromLeft")}</span>
      <div class="unit"><input type="text" data-testid="place-left" use:numeric={{ key: item, accepted, value: placement.from_left, digits: 3, step: 0.05, min: 0, max: 500, onchange: (v) => onplace(null, v, null) }} /><em>m</em></div>
    </label>
    <label title={t("place.fromRightHint")} {...focus("right")}>
      <span>{t("place.fromRight")}</span>
      <div class="unit"><input type="text" data-testid="place-right" use:numeric={{ key: item, accepted, value: placement.from_right, digits: 3, step: 0.05, min: 0, max: 500, onchange: (v) => onplace(null, null, v) }} /><em>m</em></div>
    </label>
  </div>
{/if}

<style>
  .place {
    display: flex;
    align-items: flex-end;
    gap: 10px 14px;
    flex-wrap: wrap;
  }
  label span {
    display: block;
    margin-bottom: 3px;
    font-size: 11.5px;
    color: var(--text-2);
    white-space: nowrap;
  }
  .unit {
    position: relative;
  }
  .unit input {
    width: var(--fw);
    padding-right: 24px;
    font-variant-numeric: tabular-nums;
  }
  .unit em {
    position: absolute;
    right: 9px;
    top: 8px;
    font-style: normal;
    color: var(--text-3);
    font-size: 13px;
    pointer-events: none;
  }
</style>
