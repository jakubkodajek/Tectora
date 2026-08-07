# Tectora — specifikace webové aplikace

> Verze 1.0 · 2026-08-04 · stav: **návrh k odsouhlasení**
> Webový nástupce stejnojmenné desktopové aplikace. Profesionální
> kalkulátor střech + MCP server pro AI.

---

## 0. Shrnutí pro rychlé čtení

**Co stavíme:** Webovou aplikaci Tectora — profesionální nástroj na výpočet
střech. Uživatel nakreslí půdorys, označí okapy a štíty, nastaví sklon
a dostane přesné výměry (plocha, hřeben, nároží, úžlabí, krajové tašky).
Nad aplikací běží MCP server, přes který LLM (Claude) umí z fotky střechy
nebo technického nákresu vyplnit zakázku, kterou člověk už jen zkontroluje.

**Klíčová rozhodnutí (odsouhlasena):**

| Rozhodnutí | Volba |
|---|---|
| Výpočetní jádro | Přepsat z Pythonu do TypeScriptu, běží v prohlížeči |
| Sdílení | Organizace (firemní workspace) + sdílení konkrétním lidem |
| Hosting | Vercel + Neon Postgres, push do `main` → produkce |
| Desktop | Web plně nahradí desktopovou verzi, data se nemigrují |
| Název | **Tectora** — aplikace i repozitář |

**Poznámka k TypeScriptu:** TypeScript není nejrychlejší jazyk — Rust, C++
nebo Go jsou v čistém výpočtu podstatně rychlejší. Pro tenhle projekt je ale
i tak správná volba, a to ze čtyř důvodů: (1) je to jediný jazyk, který běží
nativně v prohlížeči, takže výpočet proběhne u uživatele bez čekání na server;
(2) jeden jazyk na frontendu, backendu i v MCP serveru znamená jednu sadu
typů a jeden build; (3) rychlost tady stejně nerozhoduje — výpočet střechy
je otázka jednotek milisekund i v JavaScriptu; (4) obrovský ekosystém knihoven
pro 3D, autentizaci a UI. Takže volbu potvrzuji, jen z jiných důvodů.

---

## 1. Vize a cílový uživatel

Tectora je nástroj pro pokrývače, klempíře, projektanty a stavební firmy.
Musí splňovat tři věci najednou:

1. **Přesnost profesionálního nástroje.** Výsledky jdou přímo do nabídky
   pro zákazníka a do objednávky materiálu. Chyba stojí peníze.
2. **Ovladatelnost pro kohokoliv.** Cílová skupina zahrnuje řemeslníky
   50+, kteří nepracují s CAD denně. Rozhraní musí být čitelné, odpouštějící
   a bez skrytých funkcí.
3. **Otevřenost pro AI.** MCP server umožní, aby předvyplnění zakázky
   z fotky nebo výkresu udělal Claude a člověk to jen zkontroloval.

### 1.1 Hlavní scénáře

**S1 — Ruční výpočet (základ).** Uživatel se přihlásí Googlem, klikne
„Nová zakázka", nakreslí půdorys na plátno, označí štíty, nastaví sklon,
uvidí výsledky a exportuje výkaz do Excelu.

**S2 — AI předvyplnění.** Uživatel pošle Claudovi fotku střechy nebo
technický nákres. Claude přes MCP server založí zakázku, vloží půdorys,
nastaví hrany a sklony. Uživateli se otevřená stránka **živě aktualizuje**,
on to zkontroluje, opraví, co je potřeba, a uloží.

**S3 — Dotazování.** „Kolik mám celkem m² na zakázkách v Brně za červen?"
Claude si to přes MCP vytáhne a odpoví.

**S4 — Spolupráce.** Firma má v Tectoře organizaci. Kolega vidí zakázky,
které mu majitel nasdílel, nebo celý firemní prostor podle role.

---

## 2. Rozsah — kompletní inventář funkcí

Tohle je závazný seznam. **Fáze 1 = plná funkční parita s desktopovou
Tectorou.** Nic z tohoto seznamu se nesmí „odložit na později" bez
výslovného rozhodnutí.

### 2.1 Autentizace a účty (nové oproti desktopu)

| ID | Funkce |
|---|---|
| A-1 | Přihlášení přes Google SSO (jediná metoda, žádná hesla) |
| A-2 | Automatické vytvoření uživatelského profilu při prvním přihlášení |
| A-3 | Odhlášení, zobrazení aktuálního účtu (avatar + e-mail) |
| A-4 | Smazání účtu a všech dat na žádost uživatele (GDPR) |
| A-5 | Export všech svých dat do JSON (GDPR) |

### 2.2 Organizace a sdílení (nové oproti desktopu)

| ID | Funkce |
|---|---|
| O-1 | Uživatel může vytvořit organizaci (název, logo, doména) |
| O-2 | Role: **Vlastník** (vše vč. smazání org), **Admin** (správa členů), **Člen** (práce se zakázkami) |
| O-3 | Pozvánka člena e-mailem; přijetí přihlášením Googlem |
| O-4 | Automatické přiřazení podle e-mailové domény (volitelné, zapíná Admin) |
| O-5 | Seznam členů organizace s rolemi a možností odebrání |
| O-6 | Uživatel může být členem více organizací; přepínač organizace v hlavičce |
| O-7 | Zakázka patří buď uživateli osobně, nebo organizaci |
| O-8 | Sdílení jednotlivé zakázky konkrétním lidem: **čtení** / **úpravy** |
| O-9 | Sdílet lze na kohokoliv s Google účtem (i mimo organizaci) |
| O-10 | Přehled „Sdíleno se mnou" vedle „Moje zakázky" |
| O-11 | Odebrání sdílení, změna úrovně přístupu |
| O-12 | Audit: kdo zakázku naposledy změnil a kdy |

### 2.3 Knihovna zakázek (parita s desktopem)

| ID | Funkce | Zdroj v desktopu |
|---|---|---|
| K-1 | Úvodní stránka: uvítání, tlačítko „Nová zakázka" | `home_view.py` |
| K-2 | Mřížka karet zakázek, responzivní přeskládání | `_CardGrid` |
| K-3 | Karta: **miniatura půdorysu** (všechny budovy), název, lokalita · datum, plocha | `project_card.py` |
| K-4 | Kliknutí na kartu = otevřít v editoru | `_open()` |
| K-5 | Kontextové menu „⋮": Otevřít, Přejmenovat, Upravit, Duplikovat, Smazat | `_show_menu()` |
| K-6 | Smazání s potvrzovacím dialogem | `_confirm_delete()` |
| K-7 | Úprava metadat: název, poznámka, lokalita | `_edit_entry()` |
| K-8 | Vyhledávání / filtrování podle názvu a lokality | `_on_search()` |
| K-9 | Prázdný stav s výzvou k akci | `_EmptyState` |
| K-10 | Řazení podle data poslední úpravy (sestupně) | SQL `ORDER BY updated_at DESC` |

**Nové ve webu:** filtr podle vlastníka (moje / organizace / sdílené se mnou),
filtr podle lokality, řazení podle plochy a názvu.

### 2.4 Editor — plátno a kreslení (parita s desktopem)

| ID | Funkce | Detail |
|---|---|---|
| E-1 | Nástroj **Kreslit** | Klikáním se přidávají body |
| E-2 | Uzavření polygonu kliknutím do blízkosti prvního bodu | tolerance 12 px |
| E-3 | Živé zobrazení délky rozkreslené hrany | během tažení |
| E-4 | Nástroj **Upravit body** | tažení uzlů myší |
| E-5 | Tažení uzlu = **jeden** krok undo (ne krok za pixel) | `_push_undo` na začátku dragu |
| E-6 | Nástroj **Okapy / štíty** | přepnutí typu hrany |
| E-7 | Přepnutí kliknutím na hranu (tolerance 8 px) **nebo dovnitř střešní roviny** | `_handle_eavegable_click` |
| E-8 | Validace štítu — nepovolený štít se odmítne s hláškou | `is_valid_gable_edge_at()` |
| E-9 | Automatický návrat neplatného štítu na okap po pozdější editaci + upozornění | `revert_invalid_gables()` |
| E-10 | Nástroj **Sklon plochy** — klik na střešní rovinu otevře editaci jejího sklonu | `_handle_face_pitch_click` |
| E-11 | **Editovatelné délky hran** — klik na popisek délky otevře pole, zápis změní geometrii | `set_edge_length()` |
| E-12 | **Přesné zadávání** — pole „Délka" + 4 směrové šipky přidají další bod | `add_relative_point()` |
| E-13 | Mřížka: jemná po 0,5 m, silnější po 1 m, nejsilnější po 5 m | `_draw_grid` |
| E-14 | Přichycení k mřížce + vizuální indikátor přichycení | `snap_to_grid` |
| E-15 | Zoom kolečkem myši + tlačítky v menu, výchozí měřítko 60 px/m | `wheelEvent`, `zoom_in/out` |
| E-16 | Posun plátna (pan) pravým tlačítkem | `mouseMoveEvent` |
| E-17 | Odmítnutí sebeprotínajícího se polygonu s hláškou | `is_simple_polygon` |
| E-18 | Automatické odstranění kolineárních bodů uprostřed hrany | `drop_collinear_vertices` |
| E-19 | Tlačítko **Vymazat** přímo na plátně | `_draw_clear_button` |
| E-20 | **Undo / Redo** tlačítka + klávesové zkratky Ctrl+Z / Ctrl+Y | `undo()`, `redo()` |
| E-21 | Souřadnice kurzoru v metrech ve stavovém řádku | `cursorFmt` |

### 2.5 Editor — více budov (parita s desktopem)

| ID | Funkce |
|---|---|
| M-1 | Jedna zakázka obsahuje **více budov** (samostatných půdorysů) |
| M-2 | Tlačítko „+ Nová stavba" založí další budovu |
| M-3 | Kliknutím se vybere aktivní budova; ostatní jsou ztlumené |
| M-4 | Aktivní budova je vizuálně zvýrazněná |
| M-5 | Každá budova má **vlastní** sklon, výšku stěn, výšku budovy, přesah, polovalbu a zadní sklon |
| M-6 | Přepnutí aktivní budovy načte její parametry do panelu |
| M-7 | Výsledky v panelu = **součet přes všechny budovy** |
| M-8 | Odznak typu střechy a 3D pohled sledují aktivní budovu, 3D vykreslí všechny |
| M-9 | Pokud se některá budova nespočítá, uživatel dostane upozornění, že není v součtu |
| M-10 | Smazání budovy |
| M-11 | Pojmenování budovy |

### 2.6 Editor — parametry (parita s desktopem)

| ID | Parametr | Rozsah | Poznámka |
|---|---|---|---|
| P-1 | **Sklon** | 1–89° | krok 1°, tlačítka − / + |
| P-2 | **Výška stěn** | 1,0–10,0 m | krok 0,5 m |
| P-3 | **Výška budovy** (nad terénem) | 0,0–50,0 m | krok 0,5 m; pro věže a patra nad nižší budovou |
| P-4 | **Přesah okapu** | 0,0–2,0 m | krok 0,1 m; zmenšuje stěny dovnitř, nemění střechu |
| P-5 | **Polovalba** | 0,0–5,0 m | krok 0,1 m; hloubka useknutí štítu |
| P-6 | **Sklon zadní** | 0 (= „—") nebo 1–89° | asymetrická sedlová |
| P-7 | **Typ střechy** | odznak, automaticky | pultová / sedlová / valbová / polovalbová / stanová / obecná |
| P-8 | **Sklon jednotlivé roviny** | 1–89° | přes nástroj „Sklon plochy" |

**Nové parametry pro profesionální modelování** (viz [ENGINE.md](ENGINE.md) §6,
zobrazují se až po kliknutí na konkrétní prvek — ne v panelu):

| ID | Parametr | Rozsah | Kde se nastaví |
|---|---|---|---|
| P-9 | **Sklon jednotlivé hrany** | 1–89° | klik na hranu |
| P-10 | **Výška okapu jednotlivé hrany** | 0–50 m | klik na hranu |
| P-11 | **Vikýř** — typ, šířka, hloubka, výška, sklon | — | klik na rovinu → Přidat vikýř |
| P-12 | **Otvor** — komín, střešní okno, prostup | — | klik na rovinu → Přidat otvor |
| P-13 | **Materiál roviny** | z katalogu | klik na rovinu |
| P-14 | **Prořez** | 0–30 % | panel výsledků, návrh podle členitosti |

### 2.7 Editor — vizualizace 2D (parita s desktopem)

| ID | Funkce |
|---|---|
| V-1 | Vykreslení půdorysu, uzly jako uchopitelné kroužky |
| V-2 | Barevné odlišení typů hran: okap vs. štít |
| V-3 | Osnova střechy po výpočtu: hřeben / nároží / úžlabí, každé svou barvou |
| V-4 | **Legenda** na plátně: Hřeben, Nároží, Úžlabí, Okap, Štít |
| V-5 | Popisky délek hran půdorysu |
| V-6 | Popisky délek prvků osnovy (hřeben, nároží, úžlabí) |
| V-7 | Popisky ploch jednotlivých střešních rovin |
| V-8 | **Tooltip s výškou** po najetí na okap nebo hřeben (absolutní výška nad terénem) |

Barvy prvků (nemění se s tématem): hřeben `#e11d48`, nároží `#9333ea`,
úžlabí `#0d9488`, okap `#2563eb`, štít `#ea580c`.

### 2.8 Editor — 3D náhled (parita s desktopem, technicky lepší)

| ID | Funkce |
|---|---|
| D-1 | Přepínač 2D / 3D |
| D-2 | Otáčení tažením myši |
| D-3 | Zoom kolečkem |
| D-4 | Reset pohledu |
| D-5 | Stěny domu pod střechou podle výšky stěn |
| D-6 | Svislé štítové stěny (trojúhelníky / lichoběžníky) |
| D-7 | Budovy v různých výškách nad terénem |
| D-8 | Stínování rovin podle normály |
| D-9 | Barevné odlišení hran podle stejné legendy jako 2D |
| D-10 | Vykreslení **všech** budov zakázky najednou |

**Technická změna:** desktop používá vlastní softwarový renderer v `QPainter`.
Web použije **Three.js přes React Three Fiber** — plynulejší, s reálným
osvětlením a stíny, a levnější na údržbu.

**Nové ve webu:** ortografické pohledy (shora / zepředu / zboku), stín podle
polohy slunce (máme souřadnice z lokality), export 3D náhledu jako PNG.

### 2.9 Modelovací a výpočetní jádro

> **Podrobná specifikace je v samostatném dokumentu [ENGINE.md](ENGINE.md).**
> Tady je jen shrnutí, protože jádro je nejsložitější část projektu.

Jádro je postavené tak, aby se jím dala namodelovat **libovolná** střecha —
podle toho, jak to řeší profesionální nástroje (Chief Architect, AppliCad
Roof Wizard, Dietrich's). Stojí na třech vrstvách:

1. **Generátory** — jak roviny vzniknou: šablony střech, vážený straight
   skeleton z půdorysu, vikýře, ruční úprava roviny.
2. **Model střechy** — jediná pravda: množina rovin s odvozenou klasifikací
   hran. Nezajímá ho, čím byly roviny vytvořeny.
3. **Výměry a materiál** — počítá vždy stejně, nezávisle na způsobu zadání.

**Rozšíření proti desktopové verzi, která z toho dělá profesionální nástroj:**

| Schopnost | Desktop | Web |
|---|---|---|
| Sklon na jednotlivou hranu | ne | **ano** (násobná váha skeletonu) |
| Různé výšky okapu v jedné budově | ne | **ano** (aditivní váha) |
| Vikýře | ne | **ano**, 5 typů |
| Ruční úprava střešní roviny | ne | **ano** |
| Šablony střech s obrázkovou galerií | ne | **ano**, 12 typů |
| Mansarda, lámaná, motýlková, pilová, věžová | ne | **ano** |
| Napojení na stěnu (oplechování) | ne | **ano** |
| Sloučení sousedících střech do úžlabí | ne | **ano** |
| Otvory (komíny, střešní okna) | ne | **ano** |
| Materiálový výkaz s prořezem | ne | **ano** (volitelné) |
| Kontrola vlastní správnosti (invarianty) | částečně | **ano**, po každém výpočtu |

**Vypočítané veličiny** — celkem, po rovinách i po budovách: plocha skloněná
i půdorysná, sklon a orientace roviny, délky zvlášť podle typu hrany (okap,
krajová levá/pravá, hřeben, nároží, úžlabí, napojení na stěnu), počty nároží
a úžlabí, výška hřebene, plocha štítových stěn, plocha a obvod otvorů.

**Vlastnosti, které musí platit vždy:**

- **Determinismus** — stejný vstup dá vždy bit-identický výstup.
- **Přesnost** — odchylka ≤ 1 mm a ≤ 0,001 m² proti referenčnímu výpočtu.
- **Kreslený polygon je obrys střechy (okapová hrana)**, ne obrys zdí.
- **Sebekontrola** — po každém výpočtu se ověří geometrické invarianty.
  Když neplatí, engine vrátí **chybu, ne špatné číslo**.
- **Robustnost** — neplatný vstup nikdy nespadne.

### 2.10 Import, export a soubory

| ID | Funkce | Poznámka |
|---|---|---|
| X-1 | Export výkazu do **Excelu (.xlsx)** — totály + rozpis po rovinách | parita |
| X-2 | Export výkazu více budov — sekce na budovu + součty zakázky | parita |
| X-3 | Uložení / načtení zakázky jako **.tectora** (JSON) | nástupce `.tectora` |
| X-4 | Excel šablona pro vstup + import z ní | parita |
| X-5 | **Export do PDF** — výkaz s náhledem střechy | nové |
| X-6 | Export 2D osnovy jako SVG / PNG | nové |
| X-7 | Export výsledků jako CSV | nové |

### 2.11 Lokalita

| ID | Funkce |
|---|---|
| L-1 | Pole lokality s **našeptávačem** (OpenStreetMap / Nominatim) |
| L-2 | Uložení názvu místa + zeměpisných souřadnic |
| L-3 | Lokalita je nepovinná; při výpadku sítě se pole chová jako prosté textové |
| L-4 | Dodržení pravidel Nominatimu: identifikace User-Agentem, omezení frekvence, cache |

**Nové ve webu:** volání Nominatimu jde přes náš server (chrání IP uživatelů
a umožňuje sdílenou cache), mapka s pinem u zakázky.

### 2.12 Nastavení a lokalizace

| ID | Funkce |
|---|---|
| N-1 | Jazyk: **čeština, slovenština, angličtina** — kompletní překlad, žádné natvrdo zadané texty |
| N-2 | Motiv: světlý / tmavý / podle systému |
| N-3 | Nastavení se ukládá na profil uživatele (platí na všech zařízeních) |
| N-4 | Jednotky vždy metry, m², stupně |
| N-5 | Formátování čísel podle jazyka (desetinná čárka v cs/sk) |

### 2.13 MCP server (nové — Fáze 2)

MCP server je samostatný balíček, který dává Claudovi (nebo jinému LLM)
přístup k Tectoře. Nahrazuje dnešní CLI.

**Nástroje (tools):**

| Nástroj | Popis |
|---|---|
| `list_roofs` | Seznam zakázek s filtrem (jméno, lokalita, datum, organizace) |
| `get_roof` | Načte celou zakázku včetně geometrie a výsledků |
| `create_roof` | Založí novou zakázku (název, poznámka, lokalita) |
| `update_roof_metadata` | Změní název / poznámku / lokalitu |
| `set_footprint` | Nastaví půdorys budovy: body + typy hran |
| `set_building_params` | Sklon, výška stěn, výška budovy, přesah, polovalba, zadní sklon |
| `add_building` / `delete_building` | Správa budov v zakázce |
| `calculate` | Spustí výpočet a vrátí kompletní výsledky |
| `export_report` | Vygeneruje XLSX / PDF a vrátí odkaz ke stažení |
| `geocode` | Našeptá místa podle dotazu |
| `get_schema` | Vrátí JSON schéma zakázky — kontrakt pro LLM |
| `validate_footprint` | Ověří platnost polygonu **bez** uložení (pro pokusy AI) |

**Klíčová vlastnost — živá aktualizace.** Když Claude přes MCP zakázku
změní, otevřená stránka v prohlížeči se **do 500 ms sama překreslí
a přepočítá**. Realizace: server pošle událost přes Server-Sent Events,
klient si stáhne novou verzi. Uživatel vidí jemnou indikaci „Aktualizováno
z AI" a tlačítko **Vrátit zpět**.

**Bezpečnost MCP:**

- Autentizace přes OAuth token vázaný na konkrétního uživatele.
- AI má **přesně stejná práva jako uživatel**, jehož jménem jedná —
  nikdy víc.
- Každá změna z MCP je v historii označená jako „provedeno AI" se jménem
  modelu a časem.
- Změny z MCP jsou **vratné** — historie verzí umožní návrat.
- Mazání zakázek přes MCP vyžaduje potvrzení uživatele v aplikaci.

**Scénář s fotkou:** Claude si fotku přečte sám (má vidění), z ní odvodí
rozměry a tvar a zavolá `set_footprint` + `set_building_params`. Tectora
sám žádné LLM API nevolá — zůstává deterministickým nástrojem. Toto je
záměr: výpočty musí být ověřitelné a opakovatelné.

---

## 3. Architektura

### 3.1 Přehled

```
┌──────────────────────────────────────────────────────────┐
│  PROHLÍŽEČ                                                │
│  ┌────────────────────────────────────────────────────┐  │
│  │  Next.js (React) — UI                              │  │
│  │  ├─ Plátno 2D           (Canvas 2D API)            │  │
│  │  ├─ Náhled 3D           (Three.js / R3F)           │  │
│  │  └─ @tectora/core        ← VÝPOČET BĚŽÍ TADY        │  │
│  └────────────────────────────────────────────────────┘  │
└───────────────────────────┬──────────────────────────────┘
                            │ tRPC (typované volání)
                            │ SSE (živé aktualizace)
┌───────────────────────────▼──────────────────────────────┐
│  SERVER (Vercel)                                          │
│  ├─ Auth.js — Google SSO, relace                          │
│  ├─ API — zakázky, organizace, sdílení                    │
│  ├─ Generování XLSX / PDF                                 │
│  ├─ Proxy na Nominatim (cache, rate-limit)                │
│  └─ @tectora/core  ← stejný balíček, pro MCP a validaci    │
└───────────────────────────┬──────────────────────────────┘
                            │
        ┌───────────────────┼───────────────────┐
        ▼                   ▼                   ▼
┌──────────────┐   ┌────────────────┐   ┌──────────────┐
│ Neon         │   │ Blob úložiště  │   │ MCP server   │
│ Postgres     │   │ (exporty,      │   │ (@tectora/mcp)│
│              │   │  fotky)        │   │      ▲       │
└──────────────┘   └────────────────┘   └──────┼───────┘
                                               │
                                          Claude / LLM
```

### 3.2 Monorepo

```
tectora/
├── apps/
│   ├── web/                 # Next.js aplikace (UI + API)
│   └── mcp/                 # MCP server
├── packages/
│   ├── core/                # @tectora/core — výpočetní jádro (čistý TS)
│   │   ├── footprint.ts     #   polygon, typy hran, validace
│   │   ├── skeleton.ts      #   straight skeleton
│   │   ├── roof.ts          #   střešní roviny, klasifikace hran
│   │   ├── calculator.ts    #   přesné vzorce pro obdélníkové typy
│   │   ├── measurements.ts  #   výměry
│   │   └── types.ts         #   sdílené typy a JSON schéma
│   ├── db/                  # schéma databáze + migrace (Drizzle)
│   ├── i18n/                # překlady cs / sk / en
│   ├── ui/                  # sdílené komponenty (design systém)
│   └── export/              # generátory XLSX / PDF / SVG
└── .github/workflows/       # CI/CD
```

**Proč monorepo:** `@tectora/core` používá web, MCP server i testy. Jedna
kopie jádra = nemůže se stát, že web a AI spočítají něco jiného.

### 3.3 Technologie

| Vrstva | Volba | Proč |
|---|---|---|
| Jazyk | TypeScript (striktní režim) | typová bezpečnost přes celý stack |
| Framework | Next.js 15, App Router | server komponenty, jeden deploy |
| UI | React 19 + Tailwind CSS + shadcn/ui | rychlý vývoj, přístupné komponenty |
| Plátno 2D | Canvas 2D API | plná kontrola nad vykreslením, výkon |
| 3D | Three.js + React Three Fiber | standard, plynulé, s osvětlením |
| API | tRPC | typy sdílené mezi klientem a serverem bez generátorů |
| Databáze | Neon Postgres + Drizzle ORM | serverless, migrace v kódu, větvení DB |
| Auth | Auth.js (NextAuth) + Google | ověřená knihovna, SSO za pár hodin |
| Stav | Zustand + TanStack Query | jednoduchý lokální stav + cache serveru |
| Testy | Vitest (jednotkové), Playwright (E2E) | rychlé, standardní |
| Formuláře | React Hook Form + Zod | validace sdílená s API a MCP |
| Monorepo | pnpm workspaces + Turborepo | rychlé buildy s cache |

### 3.4 Zásada závislostí

Zachováváme princip hexagonální architektury z desktopové verze:

```
UI / API / MCP  ──volá──►  aplikační logika  ──používá──►  @tectora/core
```

`@tectora/core` **nesmí** importovat React, Next.js, databázi ani nic
z prohlížeče. Je to čistá funkce: vstup → výstup. Díky tomu se testuje
bez UI a běží stejně na klientu i na serveru.

---

## 4. Datový model

```
users              organizations        org_members
├ id               ├ id                 ├ org_id
├ google_id        ├ name               ├ user_id
├ email            ├ slug               ├ role (owner|admin|member)
├ name             ├ logo_url           └ joined_at
├ avatar_url       ├ email_domain
├ locale (cs|sk|en)├ auto_join
├ theme            └ created_at
└ created_at

roofs                          roof_shares
├ id                           ├ roof_id
├ owner_user_id                ├ user_id (nebo pozvánka na e-mail)
├ org_id (nullable)            ├ permission (view|edit)
├ name                         ├ granted_by
├ note                         └ granted_at
├ location_name
├ lat, lon                     roof_versions
├ data (jsonb)  ← geometrie    ├ id
├ result (jsonb) ← cache       ├ roof_id
├ created_by                   ├ data (jsonb)
├ updated_by                   ├ author (user|ai)
├ created_at                   ├ ai_model (nullable)
└ updated_at                   └ created_at
```

### 4.1 Formát zakázky (`roofs.data`) — kontrakt pro AI

Vychází ze schématu 2.0 z desktopové verze, rozšířený o sklony jednotlivých rovin.

```json
{
  "schema_version": "3.0",
  "units": "m",
  "buildings": [
    {
      "name": "Hlavní budova",
      "footprint": {
        "vertices": [[0, 0], [12, 0], [12, 8], [0, 8]],
        "edges": [
          { "type": "eave" },
          { "type": "gable" },
          { "type": "eave" },
          { "type": "gable" }
        ]
      },
      "pitch_deg": 35.0,
      "pitch_back_deg": null,
      "half_hip_m": 0.0,
      "overhang_m": 0.5,
      "wall_height_m": 2.5,
      "base_height_m": 0.0,
      "face_pitches": {}
    }
  ]
}
```

- `vertices` — body v metrech, proti směru hodinových ručiček, polygon
  se uzavírá implicitně.
- `edges[i]` — typ hrany mezi bodem `i` a `i+1`: `"eave"` (okap) nebo
  `"gable"` (štít).
- `pitch_back_deg` — zadní sklon pro asymetrickou sedlovou; `null` = symetrická.
- `half_hip_m` — hloubka useknutí štítu (polovalba); `0` = klasická sedlová.
- `overhang_m` — přesah okapu; zmenšuje stěny dovnitř, nemění střechu.
- `base_height_m` — zvednutí budovy nad terén.
- `face_pitches` — přepis sklonu konkrétní roviny, klíčem je název roviny.

### 4.2 Model oprávnění

Přístup k zakázce má uživatel, pokud platí alespoň jedno:

1. Je jejím vlastníkem (`owner_user_id`).
2. Zakázka patří organizaci, jejímž je členem (`org_id`).
3. Je mu explicitně nasdílená (`roof_shares`).

Právo **úprav** má vlastník, Admin/Vlastník organizace, a ten, kdo má
sdílení s `permission = edit`. Ostatní mají jen čtení.

Kontrola oprávnění probíhá **na serveru u každého volání** — nikdy jen
skrytím tlačítka v UI.

---

## 5. Nefunkční požadavky

| ID | Požadavek |
|---|---|
| NF-1 | **Výpočet do 50 ms** pro běžnou střechu (běží lokálně, bez serveru) |
| NF-2 | **Překreslení plátna do 16 ms** (60 snímků/s) při tažení uzlu |
| NF-3 | Načtení úvodní stránky do 1,5 s na běžném připojení |
| NF-4 | Živá aktualizace z MCP do 500 ms |
| NF-5 | **Přesnost** ≤ 1 mm / ≤ 0,001 m² proti referenci; zaokrouhlení jen při zobrazení |
| NF-6 | **Determinismus** — stejný vstup, stejný výstup, vždy |
| NF-7 | Přístupnost **WCAG 2.1 AA** (viz §6) |
| NF-8 | Funguje v Chrome, Edge, Firefox, Safari — poslední 2 verze |
| NF-9 | Použitelné na tabletu (dotykové ovládání plátna) |
| NF-10 | Data v EU (Neon region `eu-central-1`) |
| NF-11 | Denní automatické zálohy databáze, obnovení do 24 h zpět |
| NF-12 | Žádná ztráta rozpracované práce — automatické ukládání konceptu |
| NF-13 | Neplatný vstup nikdy neshodí aplikaci |

---

## 6. Použitelnost pro uživatele 50+

Tohle je **explicitní požadavek**, ne doporučení. Konkrétní pravidla:

| ID | Pravidlo |
|---|---|
| U-1 | Základní velikost písma **16 px**, nikdy pod 14 px |
| U-2 | Klikací plochy minimálně **44 × 44 px** |
| U-3 | Kontrast textu minimálně **4,5 : 1**, u velkého textu 3 : 1 |
| U-4 | Každá ikona má **textový popisek** — nikdy samotná ikona bez textu |
| U-5 | Maximálně **7 akcí** v hlavní liště nástrojů |
| U-6 | Nastavení jde měnit i **číselně**, ne jen tažením |
| U-7 | Chybové hlášky říkají **co dělat**, ne jen co je špatně |
| U-8 | Žádná akce bez zpětné vazby — vždy potvrzení nebo viditelná změna |
| U-9 | Ničivé akce (smazat) vždy s potvrzením |
| U-10 | Undo dostupné odkudkoliv |
| U-11 | Žádné časové limity ani mizející oznámení dřív než za 5 s |
| U-12 | Průvodce prvním výpočtem — 4 kroky, kdykoliv přeskočitelný |
| U-13 | Nápověda dostupná z každé obrazovky, s obrázky |
| U-14 | Plné ovládání klávesnicí, viditelný fokus |
| U-15 | Odpovídající popisky pro čtečky obrazovky |
| U-16 | Respektování systémového nastavení „omezit pohyb" |

---

## 7. CI / CD

### 7.1 Pipeline

```
push do větve
   ├─► Lint (ESLint) + typová kontrola (tsc --noEmit)
   ├─► Jednotkové testy (Vitest) — jádro musí mít pokrytí ≥ 90 %
   ├─► Golden-file testy jádra — porovnání s referenčními hodnotami
   ├─► Build
   ├─► E2E testy (Playwright) na náhledovém prostředí
   └─► Náhledová URL na Vercelu (každý PR má vlastní)

merge do main
   ├─► Vše výše
   ├─► Migrace databáze (Drizzle, dopředu kompatibilní)
   ├─► Nasazení do produkce
   ├─► Kontrola zdraví aplikace
   └─► Při selhání automatický návrat na předchozí verzi
```

### 7.2 Pravidla

- Do `main` se nedá pushnout přímo — jen přes PR se zeleným CI.
- **Migrace databáze musí být dopředu kompatibilní** (stará verze aplikace
  funguje s novým schématem), aby nasazení nezpůsobilo výpadek.
- Verzování podle Conventional Commits, changelog se generuje automaticky.
- Sledování chyb: Sentry. Analytika: Vercel Analytics.
- Tajné klíče v proměnných prostředí Vercelu, nikdy v repozitáři.

### 7.3 Prostředí

| Prostředí | Větev | Databáze |
|---|---|---|
| Produkce | `main` | Neon — hlavní |
| Náhled | každý PR | Neon — větev z hlavní (kopie) |
| Lokální | — | Docker Postgres nebo Neon větev |

---

## 8. Plán dodávek

### Fáze 0 — Základ (týden 1–2)
- Monorepo, TypeScript, CI/CD od prvního dne
- Google SSO, uživatelský profil
- Databáze, migrace, nasazení na Vercel
- Prázdná aplikace, která **jde nasadit do produkce**

### Fáze 1 — Modelovací jádro (týden 2–7)
- **1a** Model střechy: roviny, řešič průniků, odvozená klasifikace hran,
  kontrola invariantů ([ENGINE.md](ENGINE.md) §3)
- **1b** Šablony střech — všech 12 typů včetně mansardy, lámané, motýlkové,
  pilové a věžové
- **1c** Nevážený straight skeleton — přenos z Pythonu, **testy napřed**
- **1d** Výměry: plochy, délky podle typu hrany, počty
- Přenesení všech ~90 testů z desktopové verze 1:1 + fuzz testy na invarianty
- **Brána kvality:** jádro musí dát na všech testech identické výsledky
  jako Python. Bez toho se nepokračuje.

### Fáze 2 — Editor 2D (týden 7–11)
- Plátno, mřížka, přichycení, zoom, posun
- Všechny čtyři nástroje (Kreslit, Upravit body, Okapy/štíty, Sklon plochy)
- Přesné zadávání, editovatelné délky hran
- Undo / redo
- Více budov
- Panel parametrů a výsledků
- Osnova, legenda, popisky, tooltipy s výškou
- **Galerie tvarů střech** (úroveň 1 ovládání — viz [ENGINE.md](ENGINE.md) §6)

### Fáze 3 — Knihovna a 3D (týden 11–14)
- Úvodní stránka, karty, miniatury, vyhledávání, CRUD
- 3D náhled v Three.js
- Export XLSX, PDF, SVG
- Lokalita s našeptávačem
- Lokalizace cs / sk / en, světlý a tmavý motiv

### Fáze 4 — Spolupráce (týden 14–17)
- Organizace, členové, role, pozvánky
- Sdílení zakázek, „Sdíleno se mnou"
- Historie verzí a audit

### Fáze 5 — Pokročilé modelování (týden 17–22)
- **Vážený straight skeleton** — sklon a výška okapu na jednotlivou hranu
- **Vikýře** — pultový, sedlový, valbový, polovalbový, trojúhelníkový
- **Ruční úprava střešní roviny** (únikový východ)
- **Slučování sousedících střech** do společných úžlabí
- **Otvory** — komíny, střešní okna, prostupy

### Fáze 6 — MCP server (týden 22–25)
- MCP server se všemi nástroji
- OAuth autentizace
- Živá aktualizace přes SSE
- Označení změn od AI + možnost vrácení
- End-to-end test celého toku: fotka → Claude → zakázka → kontrola

### Fáze 7 — Materiál a doladění (týden 25–29)
- **Materiálový výkaz** s profily materiálů a prořezem
- Průvodce prvním výpočtem, vysvětlivky pojmů s obrázky
- Audit přístupnosti
- Optimalizace výkonu
- Testování s reálnými uživateli 50+

---

## 9. Rizika

| Riziko | Dopad | Opatření |
|---|---|---|
| Straight skeleton se v TS zachová jinak než v Pythonu | Špatné výsledky u složitých tvarů | Golden-file testy proti Pythonu jako brána kvality |
| **Vážený skeleton** je matematicky náročný a má zrádné okrajové případy | Zpoždění fáze 5, chybné výměry | Přesná aritmetika na predikátech, kontrola invariantů po každém výpočtu, fuzz testy; nevážená verze funguje dřív, takže nic neblokuje |
| Pokročilé funkce zahltí uživatele 50+ | Ztráta cílové skupiny | Tři úrovně ovládání, pokročilé jen po kliknutí na prvek, testování s reálnými uživateli |
| Vykreslování plátna se zasekává u velkých zakázek | Špatná použitelnost | Vykreslování ve vrstvách, cache osnovy, měření od začátku |
| Nominatim omezí frekvenci dotazů | Nefunkční našeptávač | Proxy s cache a odkladem, degradace na prosté textové pole |
| AI vygeneruje nesmyslnou geometrii | Nedůvěra uživatele | `validate_footprint` bez uložení, vždy vyžádaná kontrola člověkem, vratné změny |
| Rozsah funkcí naroste | Nedodání | Tenhle seznam je závazný; nové nápady jdou do Fáze 7+ |

---

## 10. Mimo rozsah

- Výpočet krovu, krokví a statiky (jiná kategorie nástrojů — Dietrich's, SEMA)
- Fotogrammetrie a měření z leteckých snímků (EagleView)
- Tepelné a vlhkostní posouzení skladby
- Mobilní nativní aplikace
- Placené plány a fakturace
- Napojení na skladové a fakturační systémy
- Tectora sám nevolá LLM API — AI běží vně a řídí nástroj

*(Vikýře, otvory a materiálový výkaz byly původně mimo rozsah — po rešerši
profesionálních nástrojů jsou zařazené do fází 5 a 7.)*

---

## 11. Otevřené otázky

1. **Konvence levá / pravá krajová hrana** — v desktopové verzi je označená jako
   „ověří se na reálných příkladech". Než se jádro přepíše, potřebuju
   potvrdit na dvou třech skutečných zakázkách, že je správně.
2. **Sklony jednotlivých rovin** — nástroj „Sklon plochy" v desktopu
   existuje, ale spec ho řadí do Fáze 3 (weighted straight skeleton).
   Potřebuju vědět, jak přesně se dnes chová u obecných polygonů.
3. **Doména** — pod jakou adresou to poběží?
4. **Fotky u zakázky** — mají se ukládat fotky střech, ze kterých AI
   vycházela? (Přidalo by to úložiště a řešení soukromí.)
