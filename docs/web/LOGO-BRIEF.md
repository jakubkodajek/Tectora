# Tectora — zadání na logo

> **Stav: SPLNĚNO.** Logo je hotové, soubory jsou v
> [`assets/brand/`](../../assets/brand/), použití popisuje
> [`assets/brand/README.md`](../../assets/brand/README.md).
>
> Tenhle dokument si nech jako záznam zadání — je užitečný, až bude potřeba
> odvodit další materiály (obal, cedule, prezentace). **Nespouštěj ho znovu
> jako zadání**, dostal bys jiné logo.
>
> Vybrán byl **směr 2 — krokev jako písmeno**: vodorovná příčka nese hřeben,
> tělo se pod ní rozbíhá do dvou krokví.

---

## Zadání

Navrhni značku pro **Tectora** — profesionální nástroj na výpočet střech.

## Co produkt je

Webová aplikace pro pokrývače, klempíře a projektanty. Uživatel nakreslí
půdorys budovy, označí okapy a štíty, zadá sklon — a Tectora spočítá přesné
výměry: plochu střechy, délku hřebene, nároží, úžlabí, obvod okapu, délku
krajových tašek a materiálový výkaz. Výsledek jde přímo do nabídky pro
zákazníka a do objednávky materiálu.

## Kdo ji používá

Řemeslníci a technici, velká část přes padesát let. Pracují na stavbě,
v autě, v kanceláři. Nejsou to lidé, kteří ocení odkaz na startupovou
estetiku — ocení, když nástroj vypadá, že mu jde věřit.

## Co jméno znamená

Z řeckého **tekton** — stavitel, tesař. Je to kořen slov architekt
i tektonika. Značka má tedy odkazovat na **konstrukci a přesnost**,
ne na krytinu ani na dům.

---

## Co musí značka zvládnout

Tohle je zásadní omezení — logo bude na hodně místech a většina z nich je
malá nebo jednobarevná:

| Umístění | Nárok |
|---|---|
| Favicon prohlížeče | čitelné na **16 × 16 px** |
| Ikona aplikace na ploše | 512 × 512 px, se zaoblením |
| Hlavička aplikace | výška ~28 px, vedle názvu zakázky |
| Hlavička exportovaného výkazu | tisk, **jednobarevně černě** |
| PDF nabídka pro zákazníka | musí působit důvěryhodně vedle razítka |
| Světlý i tmavý motiv aplikace | čitelné na obojím |
| Pracovní oděv, cedule na autě | výšivka a řezaná fólie — **jedna barva, bez detailů** |

Z toho plyne: **žádné přechody, žádné stíny, žádné vlasové linky.** Značka
musí fungovat jako plocha jedné barvy. Když nefunguje jednobarevně na
16 pixelech, nefunguje.

---

## Směry, kterými bych šel

### Směr 1 — Osnova střechy v půdorysu (doporučuju)

Tohle je podle mě nejsilnější nápad, protože je **vlastní**.

Když se valbová střecha nakreslí shora, vznikne charakteristický obrazec:
obdélník, z každého rohu vybíhá šikmá čára (nároží) a uprostřed je vodorovná
čára (hřeben). Vypadá to jako obdélník s protaženým X uvnitř.

Je to **přesně to, co aplikace počítá a kreslí** — její vlastní výstup.
Zároveň je to čistě geometrický obrazec, který nevypadá jako domeček
z dětské kresby, a v oboru ho zatím nikdo nepoužívá.

Prozkoumej: zjednodušení na minimum čar, varianta jako plný tvar,
varianta jen ze čtyř nároží bez obrysu, možnost složit z něj písmeno T.

### Směr 2 — Krokev jako písmeno

Dvě šikmé linie sbíhající se do vrcholu, tedy tvar **∧**. Základní
konstrukční prvek každé sedlové střechy. Dá se z něj postavit písmeno
**T** (příčka jako hřeben, nohy jako krokve) nebo **A**.

Prozkoumej: monogram T, kde vrchní příčka je hřeben a tělo se rozbíhá
do dvou krokví.

### Směr 3 — Střešní roviny

Dvě nebo tři roviny sbíhající se do hřebene, odlišené tónem — světlejší
a tmavší plocha podle toho, jak na ni dopadá světlo. Odkazuje na facety,
které engine počítá.

Pozor: musí přežít převod do jedné barvy. Když tón zmizí, nesmí se z toho
stát beztvará skvrna.

### Směr 4 — Měřicí přesnost

Úhel, úhloměr, kótovací čára. Odkazuje na přesnost měření.
**Nejslabší směr** — je to obecné a řekne to o střechách nejmíň.
Prozkoumej jen jako protipól.

---

## Čemu se vyhnout

- **Domeček s trojúhelníkovou střechou.** Používá ho každá druhá stavební
  firma a každá realitka. Okamžitě splyne s davem.
- **Kladívko, kleště, jakékoli nářadí.** Tectora není řemeslo, je to
  měřicí nástroj.
- **Taška nebo šindel.** Zavánělo by to výrobcem krytiny — a to je přesně
  ta záměna, které se chceme vyhnout. Uživatelé kupují tašky od Terránu,
  Bramacu a Tondachu; Tectora musí být zjevně nezávislý nástroj.
- **Přechody, 3D efekty, lesk.** Nepřežije to tisk ani výšivku.
- **Slunce, obloha, mraky.** To je fotovoltaika, ne střechy.
- **Krychle a izometrické „tech" tvary.** Vypadalo by to jako blockchain.

---

## Barva

Aplikace má dnes akcentní modrou `#2563eb` a pevnou paletu střešních prvků,
která se nemění s motivem:

| Prvek | Barva |
|---|---|
| Hřeben | `#e11d48` červená |
| Nároží | `#9333ea` fialová |
| Úžlabí | `#0d9488` tyrkysová |
| Okap | `#2563eb` modrá |
| Štít | `#ea580c` oranžová |

Značka může na jednu z nich navázat — nabízí se **modrá** (drží celý vzhled
aplikace) nebo **červená hřebene** (výraznější, odlišila by značku od
rozhraní). Klidně navrhni vlastní, ale musí ladit s touhle paletou, protože
logo bude vždycky vedle ní.

Povinná je i **plně jednobarevná verze** — černá a bílá.

---

## Typografie názvu

Bezpatkové, geometrické, s dobře postavenými písmeny. Ne příliš úzké —
název se objeví i v malé velikosti. Zvaž mírně vyšší proklad mezi písmeny,
aby název působil klidně a přesně.

Zajímavá možnost k prozkoumání: nahradit **T** v názvu značkovým symbolem,
pokud vyjde ze směru 1 nebo 2 dost čitelně.

---

## Tón značky

Přesná · konstrukční · klidná · důvěryhodná · řemeslná.

**Ne:** hravá, měkká, startupová, futuristická.

Když si představíš, jak vypadá dobrý měřicí přístroj — kvalitní posuvné
měřítko nebo laserový dálkoměr — tak takhle. Věcné, čisté, bez ozdob,
ale zjevně dobře udělané.

---

## Co od návrhu chci

1. **3–4 odlišné koncepty**, každý ve dvou třech variantách
2. **Značkový symbol** samostatně (pro ikonu a favicon)
3. **Slovní značka** (název vysazený)
4. **Sestavy:** vodorovná (symbol + název vedle sebe) a stohovaná
   (symbol nad názvem)
5. **Jednobarevná verze** — černá a bílá
6. **Ikona aplikace** — 512 × 512 px, se zaoblením
7. **Favicon** — ukázka v 16 × 16 px, ať je vidět, že to obstojí
8. **Ochranná zóna a minimální velikosti**
9. **Ukázky v kontextu:** hlavička aplikace, hlavička tištěného výkazu,
   ikona na ploše, štítek na autě
10. **Barevná specifikace** — HEX, RGB, CMYK pro tisk
