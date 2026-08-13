# Tectora — značka

Symbol je plná krokev: příčka nese hřeben, tělo se rozbíhá do dvou krokví.
Poměr symbolu 100 : 79. Bez přechodů, bez stínů, bez vlasových linek.

Tahle složka je **zdroj**. Web si soubory nekopíruje ručně —
`scripts/sync-brand.mjs` je před každým `npm run dev` a `npm run build`
přenese do `apps/web/public/brand/`, které je v `.gitignore`. Logo se tedy
mění jen tady a nikde jinde.

## Soubory

| Soubor | Použití |
|---|---|
| `tectora-mark-blue.svg` | symbol, základní barevná verze |
| `tectora-mark-red.svg` | symbol, alternativa (červená hřebene) |
| `tectora-mark-black.svg` | symbol, tisk a jednobarevné použití |
| `tectora-mark-white.svg` | symbol na tmavém podkladu |
| `tectora-favicon.svg` | favicon na světlém podkladu — zesílená kresba, průhledné pozadí |
| `tectora-favicon-solid.svg` | **favicon pro web — použij tento.** Modrý podklad, bílá kresba, čte na světlém i tmavém panelu prohlížeče |
| `tectora-icon-512.svg` | ikona aplikace 512 × 512, radius 22,5 % |
| `tectora-logo-horizontal.svg` | vodorovná sestava (symbol + název) |
| `tectora-logo-horizontal-black.svg` | vodorovná sestava, jednobarevně černě |
| `tectora-logo-horizontal-white.svg` | vodorovná sestava, jednobarevně bíle |
| `tectora-logo-stacked.svg` | stohovaná sestava (symbol nad názvem) |

## Kam v repozitáři

Assety leží v `assets/brand/` v kořeni repozitáře, tedy mimo aplikace —
používá je webová aplikace, MCP server i tištěné výstupy. Ve webové aplikaci
je nakopíruj (nebo nasymlinkuj) do `apps/web/public/brand/`.

```html
<link rel="icon" href="/brand/tectora-favicon-solid.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/brand/tectora-icon-512.svg">
```

V Reactu vlož symbol jako inline SVG (ne přes `<img>`), aby se dal obarvit
přes `currentColor` a nezpůsobil další HTTP požadavek.

### Font Archivo — nutná podmínka

Sestavy `*-logo-*.svg` mají název vysazený jako `<text>` s fontem **Archivo
Semibold**. Když font není k dispozici, prohlížeč tiše spadne na Helveticu
a značka vypadá jinak. Proto:

- **Web:** Archivo musí být načtený (`next/font/google`) dřív, než se sestava
  vykreslí. Jinak použij jen symbol a název vysaď jako HTML.
- **Tisk, PDF, výšivka, řezaná fólie:** název **převeď na obrysy**. Zvenku
  se na dostupnost fontu nedá spolehnout.
- **Symbol samotný** (`tectora-mark-*.svg`, `tectora-favicon*.svg`,
  `tectora-icon-512.svg`) žádný font nepotřebuje — je to čistá geometrie.

## Barvy

| Prvek | HEX | RGB | CMYK |
|---|---|---|---|
| Tectora modrá | `#2563EB` | 37 · 99 · 235 | 84 · 58 · 0 · 8 |
| Červená hřebene | `#E11D48` | 225 · 29 · 72 | 0 · 87 · 68 · 12 |
| Inkoust | `#0F1419` | 15 · 20 · 25 | 0 · 0 · 0 · 100 |
| Bílá | `#FFFFFF` | 255 · 255 · 255 | 0 · 0 · 0 · 0 |

## Minimální velikosti a ochranná zóna

- Symbol samostatně: min. 16 px / 5 mm šířky
- Vodorovná sestava: min. 96 px / 24 mm
- Stohovaná sestava: min. 72 px / 18 mm
- Výšivka a řezaná fólie: min. 20 mm
- Ochranná zóna: 1 X ze všech stran, kde X = výška příčky (šířka symbolu ÷ 6,7)

## Typografie názvu

Archivo Semibold, verzálky, proklad 0,08 em. V sestavách je název vysazený
jako `<text>`; pro tisk nebo prostředí bez fontu Archivo převeďte na obrysy.
