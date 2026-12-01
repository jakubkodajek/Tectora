// The editor's window layout: the views shown and the side panel as a drawer.
import { prefs, savePrefs } from "../state/settings.svelte";

/** The side panel is a drawer over the views (the window's CSS breakpoint, `max-width: 900px`). */
export const narrowDock = () => typeof window !== "undefined" && window.matchMedia("(max-width: 900px)").matches;
export function setLayout(l: "split" | "plan" | "3d") {
  prefs.layout = l;
  savePrefs();
}
