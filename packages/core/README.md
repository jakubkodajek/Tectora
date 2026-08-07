# @tectora/core

Výpočetní jádro Tectory. Čistý TypeScript, žádné závislosti.

```bash
npm test --workspace @tectora/core
```

## Co umí

| Část | Stav |
|---|---|
| **12 šablon střech** — od pultové po mansardovou, pilovou a věžovou | ✅ přesné uzavřené vzorce |
| Straight skeleton libovolného jednoduchého polygonu | ✅ vlastní implementace, ověřená na 15 000 případech |
| Rozdělení osnovy na střešní roviny a jejich plochy | ✅ trasování rovinné mapy |
| **Klasifikace hran** — hřeben, nároží, úžlabí, krajová | ✅ odvozená z geometrie |
| **Štíty** — sklopení osnovy nad štítovou hranou | ✅ |
| **Díry v půdorysu** — dvory, atria | ✅ vlnoplocha se šíří i od nich |
| **Zastínění vyšší střechou** | ✅ plocha pod vyšší střechou se počítá jen jednou |
| **Vážený skeleton** — sklon na jednotlivou hranu | ✅ |
| **Vikýře** — pultový, sedlový, valbový, polovalbový, trojúhelníkový | ✅ |
| Sebekontrola výsledku | ✅ běží po každém výpočtu |
| Ruční úprava jednotlivé roviny | ⬜ |

## Šablony

Dvanáct tvarů, každý **přesným uzavřeným vzorcem** — ne simulací. Jsou to
pravidelné tvary, takže se geometrie dá napsat, a vzorec nemůže ujet tak, jak
umí simulace.

| Šablona | Parametry navíc |
|---|---|
| pultová, sedlová, valbová, stanová, plochá, motýlková | — |
| polovalbová | hloubka polovalby |
| valbová se štítem | hloubka valby |
| mansardová, lámaná | šířka spodní části, sklon horní |
| pilová | počet polí |
| věžová | počet stran |

Parametry navíc deklaruje jádro (`TEMPLATE_PARAMS`), takže se formulář
v aplikaci nemá jak rozejít s tím, co šablona doopravdy potřebuje.

Mansardová a lámaná navíc hlásí **zlom** (potřebuje oplechování), pilová
**plochu svislého prosklení** — kvůli němu ten tvar existuje.

Odvození je u každé šablony v komentáři. Ověřeno proti ručně spočítaným
hodnotám a limitami: polovalba s nulovou hloubkou dá sedlovou, s plnou
valbovou, a věžová o 360 stranách vyjde jako kužel.

## Přesnost

Výměry z osnovy se porovnávají s **přesnými uzavřenými vzorci** šablon —
dvě nezávisle odvozené cesty. Na 252 obdélnících × 10 veličin (valbová
i sedlová) je největší relativní odchylka **3,7 × 10⁻¹⁴ %**, tedy strojová
přesnost. Požadavek byl 0,1 %.

```bash
node scripts/precision.ts
```

## Vážený skeleton

Každá hrana může mít vlastní sklon. Vlnoplocha se pak neparametrizuje
vodorovnou vzdáleností, ale **výškou** — jinak by se roviny s různým sklonem
nemohly potkat ve společném hřebeni.

```ts
measureRoof(pudorys, 35, typyHran, [], [
  { pitchDeg: 35 },  // přední rovina
  { pitchDeg: 35 },
  { pitchDeg: 20 },  // zadní mírnější
  { pitchDeg: 35 },
]);
```

Rychlost šíření hrany je `cotg(sklon)`, takže **mírnější střecha se šíří
rychleji**. Intuice bývá obrácená: mírnější valba hřeben nezdlouží, ale
zkrátí — za stejný přírůstek výšky ukrojí z půdorysu víc.

Ověřeno proti přesným vzorcům asymetrické sedlové na čtyřech kombinacích
rozměrů a sklonů, odchylka pod 0,1 %.

Různá výška okapu funguje, pokud ji mají všechny hrany stejnou (celá střecha
se zvedne). Zlom v okapové linii mezi **sousedními** hranami se poctivě
odmítne — musel by se modelovat jako napojení na stěnu.

## Vikýře

Pět typů: pultový, sedlový, valbový, polovalbový a trojúhelníkový. Vikýř je
podřízený model na hostitelské rovině: přidá svou plochu, ubere z hostitele
půdorys, který zakryl, a v napojení vznikne úžlabí.

```ts
calculateDormer(vikyr, hostitelskaRovina, pocatekOkapu, smerOkapu, smerVzhuru);
sumDormers([a, b, c]);  // souhrn i s čistým rozdílem proti střeše bez vikýřů
```

Strmější vikýř než hostitelská rovina plochu přidá, mírnější ubere. Vikýř,
který přesahuje mimo svou rovinu, se odmítne.

## Díry v půdorysu

`skeletonize(obrys, [díra1, díra2])` a `measureRoof(obrys, sklon, typyHran, [díry])`.
Vlnoplocha se šíří od obrysu dovnitř a od díry ven; kde se potkají, vzniká
hřeben. Rohy díry dávají úžlabí, rohy obrysu nároží.

Ověřeno na čtverci 20 × 20 s dvorem 8 × 8: osnova je prstenec (3,3)–(17,17)
s výškou posunu 3 m, plocha 336 m², hřeben 56 m, okap 112 m — vše spočítané
nezávisle na papíře.

## Zastínění mezi budovami

Když jedna střecha stojí nad druhou — věž, patro nad garáží, vyšší přístavba —
plocha pod tou vyšší se do výkazu smí započítat **jen jednou**. Nižší střecha
tam fyzicky není, končí na stěně té vyšší.

```ts
const d = calculateDesign([
  { name: 'hala', footprint: hall,  pitchDeg: 30, eaveHeightM: 3 },
  { name: 'věž',  footprint: tower, pitchDeg: 30, eaveHeightM: 7 },
]);
d.totalAreaM2      // skutečná plocha
d.grossAreaM2      // kolik by vyšlo bez řešení zastínění
d.occludedAreaM2   // rozdíl, tedy kolik by se objednalo navíc
```

Rozhoduje **výška okapu**: budovu zastiňují všechny budovy s vyšším okapem.
Stejně vysoké se nezastiňují — takové patří řešit jako jeden půdorys.

Zastiňující tvar může být nekonvexní a zastínění se mohou navzájem překrývat;
plocha se pak neodečítá dvakrát. Ověřeno na 300 náhodných sestavách proti
nezávislému odhadu vzorkováním (`scripts/occlusion-check.ts`), největší
odchylka 0,52 % — v mezích šumu metody.

## Straight skeleton

Vlnoplochová simulace (wavefront propagation). **Není to port** — obě
implementace, které byly v desktopové verzi k dispozici, dávaly na
nekonvexních tvarech chybné výsledky:

- `core/straight_skeleton.py` vrací na U-tvaru uzel (2,593; 2,593), který je
  od hrany x = 4 vzdálený jen 1,407, přitom má být od všech tří hran stejně
  daleko.
- `core/_vendor/polyskel.py` vrací na ⊢-tvaru uzel (2,25; 9,00) místo
  (2,25; 8,11) — chyba 0,89 m. Navíc je pod licencí LGPL.

### Na čem stojí správnost

1. **Vrchol vlnoplochy je průsečík dvou posunutých přímek** původních hran,
   ne bod extrapolovaný podél bisektrisy. Poloha v čase t je přesně `p₀ + t·v`,
   takže se nehromadí chyba.
2. **Časy událostí se řeší analyticky**, ne hledáním průsečíku pohybujících
   se bodů.
3. **Souosé hrany po uzavření křídla** mají vlastní větev výpočtu. Nastává to
   u každého půdorysu tvaru L, T, U nebo ⊢ — tedy prakticky u každé budovy.
4. **Osově zarovnané tvary se počítají přesně**, bez rozhýbávání vstupu
   a zpětného přichytávání, které používala předloha.

### Sebekontrola

`skeletonize()` po každém výpočtu ověří výsledek proti definici:

- uzel leží uvnitř půdorysu,
- uzel je stejně vzdálený od nejméně tří hran (jinak to není uzel skeletonu),
- z každého rohu vychází právě jedna krokev,
- vnitřní uzel má stupeň alespoň 3,
- graf je souvislý strom — hlídá, že nic nechybí.

Když něco neplatí, vyhodí `RoofGenerationError`. **Nikdy nevrátí špatné
číslo** — pokrývač objednává materiál podle těchhle výměr.

Kontroly jsou v `src/skeleton-check.ts` a jdou použít i samostatně.

### Ověření

```bash
# korpus se generuje zvlášť (do gitu nepatří, ~10 MB)
node scripts/gen-corpus.ts 10000
node --test "test/**/*.test.ts"
node scripts/finaltest.ts
```

Generátor je deterministický — stejné semínko dá stejný korpus, takže je
každá regrese reprodukovatelná. Referenční skeleton se **neukládá**: závazné
je splnění DEFINICE, které hlídá sebekontrola uvnitř `skeletonize`.

Výsledek na 10 000 náhodných polygonech (konvexní, hvězdicovité, pravoúhlé,
otočené pravoúhlé):

**9 962 spočítáno, 38 poctivě odmítnuto, 0 špatných čísel.**

Konvexní, hvězdicovité i osově zarovnané pravoúhlé půdorysy prošly bez jediné
výjimky. Všech 38 odmítnutých jsou otočené klikaté tvary z generátoru, ne
budovy — a engine u nich vrátí chybu, ne číslo.

> **Historicky:** dokud byla v repozitáři desktopová verze, porovnávali jsme
> se s polyskelem. Na tehdejším korpusu vyrobil **192 neplatných uzlů z 38 974**
> (0,49 %), zatímco náš skeleton nula. Polyskel je pod LGPL a jeho jediná
> zbývající hodnota byla tahle kontrola, takže odešel s desktopovou verzí.
> Číslo se už znovu spustit nedá; zůstává jako zaznamenaný výsledek.

## Struktura

```
src/
  geom2d.ts            vektorová geometrie
  footprint.ts         půdorys, validace, normalizace vinutí
  straight-skeleton.ts vlnoplochová simulace
  skeleton-check.ts    kontroly proti definici
  roof-faces.ts        rozdělení osnovy na střešní roviny
  roof-measures.ts     klasifikace hran a výkaz výměr
  gable.ts             sklopení štítů
  polygon-clip.ts      triangulace a ořez (pro zastínění)
  design.ts            zakázka o více budovách
  index.ts             šablony střech + veřejné rozhraní
scripts/
  gen_reference.py     generátor korpusu (potřebuje polyskel z desktopu)
  compare.ts           porovnání s polyskelem
  whoiswrong.ts        kdo z obou vyrábí neplatné uzly
  finaltest.ts         souhrn: spočítáno / odmítnuto / špatně
  smoke.ts             šest známých tvarů
  precision.ts         odchylka od přesných vzorců
  occlusion-check.ts   zastínění proti vzorkování
```
