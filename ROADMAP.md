# Tectora — roadmapa

> **Aktuální plán postupu:**
> [docs/plans/2026-08-05-do-pouzitelneho-nastroje.md](docs/plans/2026-08-05-do-pouzitelneho-nastroje.md)

Legenda: `[ ]` plánováno · `[~]` rozpracováno · `[x]` hotovo

---

## Hotovo

### Výpočetní jádro (`@tectora/core`)

- [x] Přesné uzavřené vzorce pro **všech 12 šablon** z galerie — od pultové
      po mansardovou, pilovou a věžovou
- [x] Vlastní straight skeleton pro libovolný jednoduchý polygon
- [x] Sebekontrola proti definici po každém výpočtu — chyba místo špatného čísla
- [x] Ověření na 10 000 náhodných polygonech: 9 962 spočítáno, 38 odmítnuto, **0 špatných čísel**
- [x] Rozdělení osnovy na střešní roviny a jejich plochy
- [x] Klasifikace hran — hřeben, nároží, úžlabí, krajová; odvozená z geometrie
- [x] Štíty (sklopení osnovy nad štítovou hranou)
- [x] Díry v půdorysu — dvory, atria
- [x] Vážený skeleton — sklon na jednotlivou hranu
- [x] Zastínění mezi budovami různé výšky
- [~] Vikýře — matematika pěti typů hotová, **není napojená na výměry** (etapa 4)
- [x] Přesnost proti uzavřeným vzorcům na úrovni strojové (10⁻¹⁴ %)

### Backend (`apps/web`)

- [x] Schéma: účty, organizace, role, pozvánky, zakázky, sdílení, historie verzí, tokeny
- [x] Google SSO přes Auth.js
- [x] Oprávnění na jednom místě (`lib/projects.ts`) — nikdo neuvidí, na co nemá právo
- [x] Serverové akce pro zakázky, organizace a sdílení
- [x] API pro MCP s ověřením tokenem

### MCP server (`tectora-mcp-server`)

- [x] Sedm nástrojů — čtyři výpočetní bez účtu, tři nad knihovnou
- [x] Podle oficiálního návodu: anotace, `outputSchema`, stránkování, striktní vstupy
- [x] stdio i bezstavové Streamable HTTP
- [x] Ověření přes skutečný protokol na obou přenosech

### Rozhraní (`apps/web`)

- [x] Knihovna zakázek, galerie tvarů, rychlý výpočet ze šablony
- [x] Editor: kreslení, úprava bodů, přepínání okap/štít, živý výpočet
- [x] Undo/redo, zoom ke kurzoru, posun plátna, přesné zadávání délek
- [x] Sklon na jednotlivou hranu i rovinu přes panel na plátně
- [~] 3D náhled — vlastní renderer v SVG, ne Three.js podle specifikace (etapa 10)
- [x] Světlý i tmavý motiv
- [x] Správa tokenů pro AI
- [x] **Ukládání a načítání zakázek** — editor, menu karty, automatické ukládání
- [x] **57 testů webu** proti skutečnému Postgresu (PGlite ve WebAssembly)

### Infrastruktura

- [x] Monorepo, tři balíčky
- [x] CI — typy, testy, korpus, přesnost, smoke MCP, kontrola jazyka, build
- [x] Deploy připravený a nečinný, dokud nejsou tajemství
- [x] Aplikace běží na libovolném Postgresu, nejen na Neonu
- [x] Kód anglicky, texty pro pokrývače česky, hranice v `lib/engine-errors.ts`
- [x] Desktopová verze v Pythonu odstraněna

---

## Plánováno

Podrobnosti, pořadí a důvody jsou v
[plánu](docs/plans/2026-08-05-do-pouzitelneho-nastroje.md).

- [x] **1.** Zavřít smyčku — ukládání, načítání, menu karty *(nasazení čeká na přístupy)*
- [x] **2.** Poctivá galerie — všech 12 tvarů jádro počítá
- [x] **3.** Editor jako nástroj — undo, zoom, přesné zadávání, panely u hrany a roviny
- [x] **4.** Vikýře napojit do modelu střechy
- [x] **5.** Více budov v jedné zakázce
- [x] **6.** Organizace a sdílení — obrazovky
- [x] **7.** Lokalita s našeptávačem
- [x] **8.** Živá aktualizace z MCP přes SSE
- [x] **9.** GDPR a překlady — čeština, slovenština, angličtina
- [x] **10.** 3D na Three.js — stín podle slunce, ortografické pohledy, PNG
- [x] **11.** Export — PDF, XLSX, CSV, SVG, `.tectora`

Všech jedenáct etap je hotových. Zbývá jediná věc, a ta není programátorská:
**nasazení čeká na přístupy** — databázi (Neon nebo jiný Postgres), klíče ke
Google pro přihlášení a projekt na Vercelu. `deploy.yml` je připravený a bez
tajemství se přeskočí, takže nic neshodí.

### Zatím mimo plán

Otvory (komíny, střešní okna), materiálový výkaz s prořezem, napojení na
stěnu a ruční úprava roviny. Specifikace je zmiňuje, ale nikdo si je zatím
nevyžádal — až bude aplikace v provozu, bude poptávka jasnější než dnešní
odhad.

---

## Historie

Tectora začínala jako desktopová aplikace v Pythonu s CLI (fáze 1) a plánem
na CLI režim pro AI (fáze 2). Obojí nahradila webová verze: výpočet běží
přímo v prohlížeči a roli CLI převzal MCP server. Původní roadmapa i kód
zůstávají v historii gitu.
