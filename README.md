# Tectora — kalkulátor střech

Webová aplikace pro pokrývače: nakreslíte půdorys, nastavíte sklon a Tectora
spočítá plochu střechy, hřeben, nároží, úžlabí i krajové tašky. Všechno
v metrech, m² a stupních.

**Podle těchhle čísel se objednává materiál.** Když zadání geometricky nedává
smysl, engine vrátí chybu — ne odhad.

## Co v repozitáři je

| | |
|---|---|
| [`packages/core`](packages/core) | Výpočetní jádro. Čistý TypeScript, žádné závislosti, běží v prohlížeči i na serveru. |
| [`packages/mcp`](packages/mcp) | MCP server — dá Claudovi počítat střechy a pracovat s knihovnou zakázek. |
| [`apps/web`](apps/web) | Next.js aplikace: knihovna zakázek, editor s plátnem a 3D náhledem. |
| `docs/` | Návrh rozhraní, specifikace a plány. |
| `assets/brand` | Značka — logo, symbol, favikony. **Zdroj**, viz níž. |
| `scripts/` | Kontroly a údržba napříč repozitářem. |

### Proč `apps/` a `packages/`, a ne jedno `src/`

Tohle je monorepo s npm workspaces a tenhle rozpad je pro ně konvence.
Není to jen úklid — ta hranice něco vynucuje: `packages/core` má **nulové
závislosti** a testuje se holým `node --test`, takže se do výpočetního jádra
nedá zatáhnout React ani nic z Nextu. Společné `src/` v kořeni by tuhle
hranici zrušilo, a s ní i jistotu, že jádro půjde spustit kdekoliv.

Každý workspace má svoje `src/` (nebo `app/`) uvnitř.

### Značka má jedno místo

Logo se mění **jen v `assets/brand/`**. Next umí statické soubory servírovat
pouze z `public/`, takže tam kopie být musí — vyrábí ji
`scripts/sync-brand.mjs` před každým `npm run dev` i `npm run build` a je
v `.gitignore`. Dřív tam ležela druhá ručně udržovaná kopie a nic ji
nesynchronizovalo: kdo změnil logo tam, kam ho poslalo README, měnil soubor,
který web vůbec nečetl.

## Rychlý start

```bash
npm install
npm test --workspace @tectora/core
npm run dev --workspace @tectora/web
```

Aplikace jde spustit **i bez databáze** — knihovna pak ukáže ukázkový obsah
a editor s výpočtem funguje dál, protože jádro běží v prohlížeči. Nastavení
backendu je v [apps/web/README.md](apps/web/README.md).

## Co jádro umí

- Přesné uzavřené vzorce pro obdélníkové šablony (pultová, sedlová, valbová, stanová)
- Vlastní **straight skeleton** pro libovolný jednoduchý půdorys — L, T, U, kříž
- **Vážený skeleton**: sklon na jednotlivou hranu
- Díry v půdorysu (dvory, atria), štíty, vikýře
- Klasifikace hran na hřeben, nároží, úžlabí a krajovou — odvozená z geometrie
- Zastínění mezi budovami různé výšky

Každý výpočet si po sobě ověří geometrické invarianty. Podrobnosti a čísla
z ověření jsou v [packages/core/README.md](packages/core/README.md).

## Ověření

```bash
npm run ci
```

Projede úplně to samé, co GitHub Actions: typovou kontrolu všech balíčků,
133 testů jádra, smoke MCP serveru přes skutečný protokol, kontrolu jazyka
a build webu.

Navíc v CI, protože to trvá déle:

```bash
npm run corpus          # vygeneruje 10 000 náhodných polygonů
node packages/core/scripts/precision.ts
node packages/core/scripts/occlusion-check.ts
```

Nasazení je v [`.github/workflows/deploy.yml`](.github/workflows/deploy.yml).
Zatím nikam nenasazuje — bez tajemství `VERCEL_TOKEN` se přeskočí, takže
nikdy neshodí push. Až projekt na Vercelu vznikne, stačí doplnit tři tajemství.

## Jazyk

**Kód je anglicky** — identifikátory, komentáře, chybové hlášky knihoven
i názvy nástrojů MCP. **Texty, které vidí pokrývač, jsou v jeho jazyce:**
česky, slovensky nebo anglicky. Všechny žijí ve slovnících
v [`apps/web/lib/i18n/`](apps/web/lib/i18n/); čeština je zdroj a typ vynutí,
že ostatní mají přesně stejné klíče — chybějící překlad je chyba překladu,
ne české slovo v anglickém rozhraní. Ze stejného místa jde i formát čísel
a dat, takže se nestane, že jsou slova anglicky a desetinná čárka česky.

Chyby se přes hranici nenosí jako věty, ale jako **kódy**:
[`engine-errors.ts`](apps/web/lib/engine-errors.ts) pojmenuje, co jádro
odmítlo, [`server-errors.ts`](apps/web/lib/server-errors.ts) totéž pro
serverové akce. Větu z kódu udělá až obrazovka — server ani jádro nevědí,
jaký jazyk si prohlížeč vybral.

V jednom jazyce zůstávají titulky karet v prohlížeči a vygenerované výkazy:
vznikají na serveru dřív, než se dá jazyk přečíst.

## Historie

Tectora začínala jako desktopová aplikace v Pythonu s CLI. Ta byla nahrazena
webovou verzí a z repozitáře odstraněna; zůstává v historii gitu. Výpočetní
jádro není port — původní implementace straight skeletonu dávaly na
nekonvexních tvarech chybné výsledky, takže vzniklo znovu a od základu.
