// Where the editor puts the keyboard after an action.
import { tick } from "svelte";

/** After the editor is left by Delete job: the library's focused row, else its search field. */
export function focusLibrary(tries = 10) {
  requestAnimationFrame(() => {
    const el = document.querySelector<HTMLElement>("tbody tr[tabindex='0'], .search input");
    if (el) el.focus();
    else if (tries > 0) focusLibrary(tries - 1);
  });
}
/** Puts the keyboard into the selected object's bar (its properties). */
export async function focusProperties() {
  await tick();
  document.querySelector<HTMLInputElement>(".editor .main .bar input:not(:disabled)")?.focus();
}
