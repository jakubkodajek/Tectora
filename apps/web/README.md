# @tectora/web

Webová Tectora. Implementace návrhu z Claude Design
(projekt „Stránka z .md souborů a assetů", soubor `Tectora.dc.html`).

```bash
npm run dev     # z kořene repozitáře
```

Běží na http://localhost:3000.

## Co je hotové

| Obrazovka v návrhu | Cesta | Stav |
|---|---|---|
| 01 Přihlášení | `/login` | ✅ **skutečné Google SSO** (čeká jen na klíče) |

| 02 Knihovna zakázek | `/` | ✅ vč. hledání a filtru podle vlastníka |
| 03 Prázdná knihovna | `/` | ✅ |
| 04 Galerie tvarů | `/new` | ✅ všech 12 tvarů |
| 05 Rychlý výpočet | `/new/[shape]` | ✅ **skutečně počítá** pro 4 šablony |
| 06–08 Editor s plátnem | `/editor` | ✅ kreslení, štíty, živé výměry, **3D náhled** |
| 21 Nastavení | `/settings` | ✅ motiv, **tokeny pro AI**; jazyk zatím ne |
| 25 Barvy a písmo | — | ✅ jako tokeny v `app/globals.css` |
| 26 Komponenty | — | ✅ jako třídy v `app/ui.css` |
| 30 Kostry knihoven | `/` | ✅ `ProjectCardSkeleton` |

Světlý i tmavý motiv, přepínání přes `data-theme` bez probliknutí při načtení.

## Co zatím není

- **Vyskakovací panely** u hrany a roviny, zadávání vikýřů myší
  (obrazovky 09–14, 28, 29). Vikýře jádro počítá, editor je zatím neumí zadat.
- **Překlady** do slovenštiny a angličtiny.
- **Nasazení** — aplikace zatím nikde neběží.

## Kde co leží

```
app/
  globals.css        design tokeny (světlý i tmavý motiv) — doslova z návrhu
  ui.css             knihovna komponent (obrazovka 26)
  page.tsx           knihovna zakázek
  login/             přihlášení
  new/               galerie tvarů + rychlý výpočet
  editor/            skořápka editoru
  settings/          nastavení
components/
  ui/                Button, Input, Stepper, Segmented, Badge, Alert, Panel…
  icons.tsx          čárové ikony + značka
lib/
  roof-shapes.ts     GENEROVÁNO z návrhu — 12 izometrických SVG
  demo-data.ts       dočasná data knihovny
```

`lib/roof-shapes.ts` se **needituje ručně**. Když se změní návrh, znovu se
vytáhne z `Tectora.dc.html` (extrakční skript v historii commitů).

## Vztah k jádru

Výpočet dělá `@tectora/core` (`packages/core`). Zatím obsahuje jen přesné
vzorce pro obdélníkové šablony, přenesené 1:1 z Pythonu, a test parity proti
referenčním hodnotám z desktopové verze. Brána kvality ze SPEC.md §8 —
shoda se všemi ~90 testy Pythonu — **splněná není**.

## Backend

Postgres přes Drizzle, přihlášení přes Auth.js a Google. **Aplikace jde
spustit i bez nich** — knihovna pak ukáže ukázkový obsah a celý výpočet
i editor fungují dál, protože jádro běží v prohlížeči.

```bash
cp .env.example .env.local   # doplnit DATABASE_URL a klíče ke Google
npx drizzle-kit migrate      # vytvoří tabulky
```

Deset tabulek: účty a sezení (Auth.js), organizace s rolemi a pozvánkami,
zakázky s historií verzí, sdílení na e-mail a tokeny pro MCP.

### Kdo smí co

Oprávnění se ověřuje v `lib/projects.ts` a nikde jinde. Žádná funkce nevrátí
zakázku, na kterou uživatel nemá právo, ani kdyby znal její id — neexistující
a nepřístupná zakázka vypadají zvenku stejně.

| | čte | zapisuje | maže |
|---|---|---|---|
| vlastník osobní zakázky | ✅ | ✅ | ✅ |
| člen organizace | ✅ | ✅ | — |
| správce či vlastník organizace | ✅ | ✅ | ✅ |
| nasdílený `view` | ✅ | — | — |
| nasdílený `edit` | ✅ | ✅ | — |

Mazání je měkké, takže zakázka jde vrátit.

### Přístup pro AI

`packages/mcp` je MCP server. Token se vygeneruje v Nastavení, v databázi
z něj zůstane jen SHA-256 otisk. Platí přesně tolik, co účet, kterému patří —
prochází stejnou kontrolou oprávnění jako člověk. Změny přes MCP se značí
v historii verzí příznakem `viaMcp`.
