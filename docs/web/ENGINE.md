# Tectora — specifikace modelovacího jádra

> Verze 1.0 · 2026-08-04
> Doplňuje [SPEC.md](SPEC.md) — nahrazuje jeho kapitolu 2.9.
> Cíl: enginem jde namodelovat **libovolná** střecha, přitom běžnou střechu
> zvládne uživatel za půl minuty.

---

## 1. Co jsem zjistil o profesionálních nástrojích

Prošel jsem, jak řeší modelování Chief Architect, ArchiCAD, AppliCad Roof
Wizard, Dietrich's, DACAD / RISO-Star a měřicí služby typu EagleView.
Zjištění je jednoznačné a zásadně mění návrh:

**Profesionální nástroje se neshodují na tom, jak se střecha zadává. Shodují
se na tom, jak je uvnitř uložená.**

Uvnitř je střecha vždy **množina rovin (facet) s typovanými hranami**. Ne
„půdorys plus sklon". Půdorys je jen jeden ze způsobů, jak k rovinám dojít.

Z toho plynou tři konkrétní věci, které dnešní desktopová verze neumí
a profesionální nástroj umět musí:

**Zjištění 1 — Každá hrana má vlastní sklon i vlastní výšku okapu.**
AppliCad výslovně uvádí podporu více výšek okapů v jednom objektu. Chief
Architect nastavuje sklon jednotlivě na každé stěně, pod kterou rovina
vzniká. Desktopová verze má jeden sklon na celou budovu (a částečně sklon
na jednotlivou rovinu).
Matematicky to řeší **vážený straight skeleton**: násobná váha na hraně =
sklon té roviny, aditivní váha = výška, ve které okap začíná. Bez toho
nejde udělat pultový vikýř, přístavek s nižším okapem ani mansardu.

**Zjištění 2 — Automatické generování je jen výchozí bod, ne výsledek.**
Chief Architect vygeneruje střechu automaticky nad obvodovými stěnami
a potom **nechá uživatele každou rovinu ručně upravit** — posunout základnu,
změnit sklon, zvednout ji. To je únikový východ pro případ, kdy automatika
netrefí záměr. Bez něj je nástroj použitelný jen na to, co jeho autor předvídal.

**Zjištění 3 — Vikýře jsou samostatná kategorie, ne detail.**
Roof Wizard rozlišuje pultové, sedlové, valbové, obloukové vikýře, valbové
štíty, holandské štíty a další. Německá praxe má ustálenou typologii
(Schleppgaube, Satteldachgaube, Walmgaube, Krüppelwalmgaube, Fledermausgaube).
Vikýř není ozdoba — mění plochu, vytváří úžlabí a přidává oplechování.
Desktopová verze je nemá vůbec.

**Zjištění 4 — Výstup není jen plocha.** Měřicí zprávy uvádějí délky
zvlášť podle typu hrany, včetně **napojení na stěnu** (step flashing), a
k tomu materiálový výkaz s prořezem. Prořez se běžně počítá 10 % u jednoduché
sedlové a 15 % u členité střechy s nárožími a úžlabími; u pálené a betonové
tašky 12–15 %.

---

## 2. Architektura jádra — tři vrstvy

Celý návrh stojí na jednom rozhodnutí: **oddělit způsob zadání od modelu
a model od výpočtu.**

```
┌──────────────────────────────────────────────────────────────┐
│  VRSTVA 1 — GENERÁTORY  (jak roviny vzniknou)                 │
│                                                               │
│   Šablony        Vážený          Vikýře a        Ruční        │
│   střech         skeleton        přístavky       úprava       │
│   (parametricky) (z půdorysu)    (na rovinu)     (rovina)     │
└─────────────────────────┬────────────────────────────────────┘
                          │  všechny produkují totéž
                          ▼
┌──────────────────────────────────────────────────────────────┐
│  VRSTVA 2 — MODEL STŘECHY  (jediná pravda)                    │
│                                                               │
│   Roviny (facety)  +  Otvory  +  Řešič průniků                │
│   → hranice rovin, klasifikace hran, kontrola celistvosti     │
└─────────────────────────┬────────────────────────────────────┘
                          │
                          ▼
┌──────────────────────────────────────────────────────────────┐
│  VRSTVA 3 — VÝMĚRY A MATERIÁL                                 │
│                                                               │
│   Plochy · délky podle typu hrany · počty · prořez · materiál │
└──────────────────────────────────────────────────────────────┘
```

**Proč to takhle:** vrstva 3 nikdy neví, jestli rovinu vytvořila šablona,
skeleton, vikýř nebo ruka uživatele. Počítá vždy stejně. Přidání nového
způsobu zadání proto nikdy nemůže rozbít výpočet — a to je přesně to, co
z toho dělá engine, kterým jde namodelovat cokoliv.

---

## 3. Vrstva 2 — model střechy

### 3.1 Datový model

```ts
type RoofModel = {
  planes:      RoofPlane[]      // střešní roviny
  openings:    Opening[]        // komíny, střešní okna, prostupy
  walls:       WallSegment[]    // svislé stěny (štíty, stěny vikýřů)
  provenance:  Provenance       // čím byl model vytvořen (pro zpětnou editaci)
}

type RoofPlane = {
  id:          PlaneId
  baseline:    Segment2D        // půdorysná stopa okapu = základna roviny
  baseHeight:  number           // výška základny nad terénem  [m]
  pitch:       number           // sklon  [°]  1–89
  azimuth:     number           // směr spádu  [°]  0–360 (odvozeno z baseline)
  boundary:    Point3D[]        // hranice roviny — VÝSLEDEK řešiče, ne vstup
  material?:   MaterialRef
}

type Opening = {
  kind:        'chimney' | 'skylight' | 'roof_window' | 'vent' | 'custom'
  planeId:     PlaneId
  outline:     Point2D[]        // v souřadnicích roviny
  height?:     number           // u komína: výška nad rovinou
}
```

**Klíčové rozhodnutí:** `boundary` je *výstup* řešiče, ne vstup. Uživatel
(nebo generátor) zadává **rovinu** — kde začíná a jak je nakloněná. Kam až
sahá, dopočítá řešič z průniků se sousedy. Přesně tak to dělá Chief Architect
a je to důvod, proč tam jde rovinou pohnout a zbytek střechy se dorovná sám.

### 3.2 Řešič průniků

Vstup: množina rovin. Výstup: hranice každé roviny + klasifikované hrany.

1. **Průnik dvojic rovin** → přímka průsečnice.
2. **Ořezání** každé roviny průsečnicemi se sousedy a půdorysem.
3. **Odstranění degenerací** — roviny s nulovou plochou, duplicitní hrany.
4. **Kontrola celistvosti** — každá vnitřní hrana musí patřit právě dvěma
   rovinám. Když ne, model je vadný a engine to **nahlásí**, místo aby
   vydal špatné číslo.

### 3.3 Klasifikace hran — odvozená, ne zadaná

Tohle je jádro celé věci. Typ hrany se **nezadává**, počítá se z geometrie —
takže funguje stejně, ať roviny vznikly jakkoliv.

| Typ | Česky | Pravidlo |
|---|---|---|
| `eave` | Okap | Vodorovná, patří jedné rovině, je její nejnižší |
| `rake` | Krajová / štítová | Šikmá, patří jedné rovině, není okap |
| `ridge` | Hřeben | Vodorovná, dvě roviny, obě od ní klesají |
| `hip` | Nároží | Šikmá, dvě roviny, konvexní roh (ven) |
| `valley` | Úžlabí | Šikmá, dvě roviny, konkávní roh (dovnitř) |
| `wall_abutment` | Napojení na stěnu | Rovina končí u svislé stěny vyšší budovy |
| `dutch_ridge` | Hřeben polovalby | Vodorovná, na useknutém štítu |
| `apex` | Vrchol | Bod, kde se sbíhají ≥ 3 roviny (stanová) |
| `parapet` | Atika | Vodorovná hrana ploché střechy u zídky |

`wall_abutment` v desktopové verzi chybí a přitom je to hrana, kterou pokrývač musí
oplechovat — vzniká všude, kde přístavek dosedá na vyšší dům. Je to
standardní položka měřicích zpráv (step flashing).

### 3.4 Neměnné vlastnosti (invarianty)

Engine si po každém výpočtu ověří sám sebe. Když některá podmínka neplatí,
vrátí chybu místo čísla:

1. Σ půdorysných průmětů rovin = plocha půdorysu (± 1 mm²)
2. Plocha roviny × cos(sklon) = její půdorysný průmět
3. Každá vnitřní hrana patří právě dvěma rovinám
4. Každá hrana má přiřazený typ
5. Žádné dvě roviny se neprotínají mimo sdílenou hranu
6. Model je vodotěsný — žádná díra kromě zadaných otvorů

Tohle je největší rozdíl mezi „kalkulačkou" a profesionálním nástrojem.
Kalkulačka vždycky vrátí číslo. Profesionální nástroj řekne, že zadání
nedává smysl.

---

## 4. Vrstva 1 — generátory

### 4.1 Generátor A — šablony střech

Nejrychlejší cesta. Uživatel vybere tvar z obrázkové galerie a vyplní
rozměry. Pokrývá naprostou většinu zakázek.

| Šablona | Česky | Parametry |
|---|---|---|
| `flat` | Plochá | rozměry, spád, atika |
| `shed` | Pultová | D × Š, sklon, směr spádu |
| `gable` | Sedlová | D × Š, sklon (i asymetrický) |
| `hip` | Valbová | D × Š, sklon (i zvlášť pro valby) |
| `half_hip` | Polovalbová | D × Š, sklon, hloubka useknutí |
| `pyramid` | Stanová | strana, sklon |
| `dutch_gable` | Valbová se štítem | D × Š, sklon, výška štítu |
| `mansard` | Mansardová | D × Š, dolní a horní sklon, výška zlomu |
| `gambrel` | Lámaná (stodolová) | D × Š, dolní a horní sklon, zlom |
| `butterfly` | Motýlková | D × Š, sklon, hloubka úžlabí |
| `sawtooth` | Pilová | D × Š, počet zubů, sklony |
| `turret` | Věžová | počet stran, poloměr, sklon |
| `barrel` | Oblouková | D × Š, poloměr *(Fáze 7)* |

Šablona je jen funkce `params → RoofPlane[]`. Přidání nové šablony je
otázka jedné funkce a jednoho testu — nesahá se přitom na nic jiného.

### 4.2 Generátor B — vážený straight skeleton

Pro libovolný půdorys. Tohle je matematické srdce „namodeluj cokoliv".

**Vstup:** jednoduchý polygon (i s dírami — vnitřní dvory), a ke **každé
hraně**:

| Parametr | Význam | Odpovídá váze |
|---|---|---|
| `type` | okap / štít / napojení na stěnu | — |
| `pitch` | sklon roviny nad touto hranou | násobná váha |
| `eaveHeight` | výška okapu nad terénem | aditivní váha |

Násobná váha řídí, jak rychle se vlnoplocha od hrany šíří → různé sklony
jednotlivých rovin. Aditivní váha řídí, kdy se hrana rozjede → různé výšky
okapů. Tahle dvojice je přesně to, co popisuje Held a Palfrader, a je to
minimální matematický aparát, kterým jde vygenerovat opravdu libovolná
sedlová geometrie z půdorysu.

**Co tím vzniká automaticky:** L, T, U, křížové půdorysy, přístavky
s nižším okapem, křídla s odlišným sklonem, vnitřní dvory, mansardy
(dvě sady vah nad sebou).

**Rizika a jak je ošetřím** — tohle je nejtěžší část celého projektu
a nebudu předstírat opak:

| Riziko | Opatření |
|---|---|
| Degenerované případy (rovnoběžné hrany, souběžné události) | Přesná aritmetika na rozhodovacích predikátech, ne plovoucí čárka |
| Váhy vyrobí nesmyslnou střechu | Kontrola invariantů (§3.4) — engine to odmítne a řekne proč |
| Implementace bude mít chybu v rohovém případě | Fuzz testy na náhodných polygonech, kontrola invariantů u každého |
| Bude to trvat dlouho | Nevážená verze už funguje v Pythonu a přenese se dřív; vážená přijde jako druhý krok, ne blokující |

**Postupné zavedení:** nejdřív nevážený skeleton, teprve pak váhy. Do té doby
různé sklony a výšky okapů řeší šablony a skládání těles — uživatel není
blokovaný.

> ### ⚠️ Zjištěno při portu (2026-08-04)
>
> Desktopová verze má **dvě** implementace straight skeletonu a **nedávají
> stejný výsledek**:
>
> | Implementace | Kde | Stav |
> |---|---|---|
> | `core/straight_skeleton.py` — vlastní, Felkel–Obdržálek | testuje ji jen `tests/core/test_ss_*` | **na nekonvexních tvarech počítá špatně** |
> | `core/_vendor/polyskel.py` přes `polyskel_adapter` | volá ji `gable.folded_skeleton`, tedy `build_roof` i `build_faces` | produkční pravda, ale **licence LGPL** |
>
> Důkaz na U-tvaru: levé rameno je pás `x ∈ [0, 4]`, takže uzel skeletonu musí
> být stejně daleko od `x=0`, `x=4` i `y=0`. To splňuje jen bod `(2, 2)`
> s `t = 2`, který vrací polyskel. Vlastní implementace vrací `(2,593; 2,593)`,
> což je od `x=4` vzdálené 1,407 — chyba přes metr.
>
> **Vyřešeno: napsali jsme vlastní.** Ani jedna z existujících implementací
> nebyla použitelná jako předloha, tak vznikla nová v `packages/core/src/
> straight-skeleton.ts`. Není to port — je postavená jinak:
>
> | | Původní implementace | Naše |
> |---|---|---|
> | Poloha vrcholu | extrapolace podél bisektrisy | průsečík posunutých přímek původních hran |
> | Časy událostí | hledání průsečíku pohybujících se bodů | analytické řešení |
> | Osově zarovnané tvary | nepatrné rozhýbání vstupu a zpětné přichycení | řeší se přesně, bez triků |
> | Souosé hrany po uzavření křídla | přehlédnuté | vlastní větev výpočtu |
> | Kontrola výsledku | žádná | po každém výpočtu |
>
> **Ověření na korpusu 10 000 náhodných polygonů** (konvexní, hvězdicovité,
> pravoúhlé a otočené pravoúhlé):
>
> | | uzlů celkem | z toho neplatných |
> |---|---|---|
> | náš skeleton | 38 394 | **0** (0,00 %) |
> | polyskel | 38 974 | 192 (0,49 %) |
>
> Neplatný uzel = není stejně vzdálený od nejméně tří hran, tedy nesplňuje
> definici straight skeletonu. Test nepotřebuje žádnou referenční
> implementaci, plyne přímo z definice.
>
> Z 10 000 případů engine 9 994 spočítal a 6 odmítl (tenké otočené klikaté
> tvary, ne budovy). **Špatné číslo nevydal ani jednou** — sebekontrola z §3.4
> je zapojená přímo v `skeletonize()` a při porušení vyhodí chybu.
> Konvexní i osově zarovnané pravoúhlé půdorysy prošly bez jediné výjimky.
>
> Licenční zátěž LGPL tím odpadá.

### 4.3 Generátor C — vikýře a přístavky

Vikýř je **podřízený model připojený k hostitelské rovině**. Postup:

1. Uživatel klikne na střešní rovinu a vybere typ vikýře.
2. Zadá šířku, hloubku, výšku a sklon (vše s rozumným výchozím nastavením).
3. Engine vyřízne v hostitelské rovině otvor.
4. Vygeneruje roviny vikýře a jeho svislé stěny (boky, čelo).
5. Řešič dopočítá **úžlabí** v místě napojení.

| Typ | Česky | Německy |
|---|---|---|
| `shed_dormer` | Pultový vikýř | Schleppgaube |
| `gable_dormer` | Sedlový vikýř | Satteldachgaube |
| `hip_dormer` | Valbový vikýř | Walmgaube |
| `half_hip_dormer` | Polovalbový vikýř | Krüppelwalmgaube |
| `triangular_dormer` | Trojúhelníkový vikýř | Dreieckgaube |
| `eyebrow_dormer` | Volské oko | Fledermausgaube *(Fáze 7)* |

Stejným mechanismem se řeší **arkýře, věžičky a přístavky** — jsou to jen
další podřízené modely.

### 4.4 Generátor D — ruční úprava roviny

Únikový východ. Když automatika netrefí záměr, uživatel:

- posune **základnu** roviny (mění, kde rovina začíná),
- změní její **sklon** nebo **výšku**,
- **přidá** rovinu nakreslením,
- **smaže** rovinu.

Po každé změně řešič dopočítá průniky se sousedy. Uživatel tedy nikdy
neupravuje hranice ručně — jen řekne, jak rovina leží, a zbytek se dorovná.

**Kdy je to nutné:** historické a atypické střechy, přestavby, kde skutečnost
neodpovídá pravidlům, a případy, kdy si prostě uživatel chce něco udělat
po svém. Bez tohohle kroku by tvrzení „namodeluješ cokoliv" nebylo pravdivé.

### 4.5 Skládání a slučování těles

Zakázka může obsahovat více budov. Nově proti desktopové verzi:

- **Automatické sloučení sousedících střech ve stejné výšce okapu** —
  dvě dotýkající se budovy se před výpočtem spojí do jednoho polygonu,
  takže mezi nimi vzniknou správná **úžlabí**, ne dvě samostatné střechy
  procházející jedna druhou. Desktopová verze to výslovně nedělá a je to znát.
- **Různá výška okapu** → nižší střecha končí na stěně vyšší budovy
  hranou typu `wall_abutment`.
- Sloučení jde vypnout, když ho uživatel nechce.

---

## 5. Vrstva 3 — výměry a materiál

### 5.1 Geometrické výstupy

| Veličina | Jednotka | Rozpad |
|---|---|---|
| Plocha střechy (skutečná skloněná) | m² | celkem · po rovinách · po budovách |
| Půdorysná plocha | m² | celkem |
| Sklon a orientace roviny | °, světová strana | po rovinách |
| Délka okapu | m | celkem · po rovinách |
| Délka krajové (štítové) hrany | m | levá · pravá · celkem |
| Délka hřebene | m | celkem |
| Délka nároží | m + ks | celkem |
| Délka úžlabí | m + ks | celkem |
| Délka napojení na stěnu | m | celkem |
| Výška hřebene nad terénem | m | po budovách |
| Plocha a obvod otvorů | m², m | po otvorech |
| Plocha štítových stěn | m² | po štítech |

### 5.2 Prořez

Uživatel volí, systém navrhne podle členitosti střechy:

| Členitost | Návrh | Kritérium |
|---|---|---|
| Jednoduchá | 10 % | sedlová/pultová bez nároží a úžlabí |
| Střední | 12 % | valbová nebo 1–2 úžlabí |
| Členitá | 15 % | ≥ 3 úžlabí, vikýře, prostupy |

Návrh jde kdykoliv přepsat. U tašek se drží na horní hranici, protože se
u nich řeže hůř.

### 5.3 Materiálový výkaz

Materiál se počítá z výměr přes **profil materiálu** — datovou sadu, kterou
dodává výrobce.

```ts
type TileProfile = {
  name:           string    // "Tondach Stodo 12"
  coverWidth:     number    // krycí šířka  [m]
  coverLength:    number    // krycí délka  [m]
  piecesPerM2:    number    // ks/m²
  battenSpacing:  [number, number]  // rozteč latí min–max  [m]
  ridgeTilesPerM: number    // hřebenáčů na běžný metr
}
```

Vypočítané položky:

| Položka | Odvozeno z |
|---|---|
| Tašky (ks) | plocha × ks/m² × (1 + prořez) |
| Hřebenáče (ks) | (hřeben + nároží) × ks/bm |
| Latě (bm) | plocha ÷ rozteč latí |
| Kontralatě (bm) | plocha ÷ rozteč krokví |
| Pojistná hydroizolace (m²) | plocha × 1,15 (přesahy) |
| Okapnice (bm) | délka okapu |
| Závětrná lišta (bm) | délka krajové hrany |
| Úžlabní plech (bm) | délka úžlabí |
| Oplechování stěny (bm) | délka napojení na stěnu |
| Větrací pás hřebene (bm) | hřeben + nároží |
| Okapový žlab a svody (bm) | délka okapu |

Materiálový modul je **volitelný**. Kdo chce jen výměry, nikdy ho neuvidí.

---

## 6. Uživatelská přívětivost — tři úrovně

Tady je celý trik. Engine, který umí namodelovat cokoliv, má nutně hodně
parametrů. Kdyby je ukázal všechny najednou, byl by nepoužitelný pro toho
pokrývače v šedesáti, kvůli kterému to celé děláme.

Řešení: **tři úrovně, mezi kterými se nepřepíná — přecházejí do sebe.**

### Úroveň 1 — Rychlý výpočet (výchozí, ~30 sekund)

Uživatel vidí **obrázkovou galerii tvarů střech**. Klikne na obrázek, který
vypadá jako jeho střecha, vyplní tři čísla (délka, šířka, sklon) a má výsledek.

Nemusí vědět, že se to jmenuje „polovalbová". Pozná to podle obrázku.
Tohle je pro cílovou skupinu 50+ zdaleka nejdůležitější rozhodnutí celého
návrhu — rozpoznávání místo vybavování.

**Odhaduju, že sem spadne 70 % zakázek a uživatel se nikdy nedostane dál.**

### Úroveň 2 — Kreslení půdorysu (dnešní desktopová verze)

Když tvar není v galerii: nakreslit půdorys, označit okapy a štíty, zadat
sklon. Vše ostatní má výchozí hodnotu.

Přechod z úrovně 1: tlačítko **„Upravit tvar"** převede šablonu na půdorys
a uživatel v něm pokračuje. **Nic se neztratí** a není to jiný režim.

### Úroveň 3 — Pokročilé úpravy (skryté, dokud nejsou potřeba)

Zpřístupní se **klikem na konkrétní prvek**, ne přepnutím do „expertního
režimu":

- Klik na **hranu** → sklon a výška okapu **jen této hrany**
- Klik na **rovinu** → sklon roviny, materiál, přidat vikýř nebo otvor
- Klik na **vikýř** → jeho parametry
- Ruční úprava roviny je v menu „Pokročilé"

Zásada: **každý pokročilý parametr má výchozí hodnotu odvozenou z toho
jednoduchého.** Když uživatel nastaví sklon 35°, mají ho všechny hrany.
Teprve když jednu změní, začne se lišit — a je to na plátně vidět.

### Pravidla, která platí na všech úrovních

| # | Pravidlo |
|---|---|
| 1 | Nikdy nepožaduj hodnotu, kterou umíš odhadnout |
| 2 | Pokročilé se ukáže po kliknutí na prvek, ne v nastavení |
| 3 | Vždy jde vrátit zpět, i pokročilé změny |
| 4 | Chyba řekne co udělat: „Tato hrana nemůže být štít, protože sousedí s nárožím. Zkus štít na kratší straně." |
| 5 | Odborný pojem má vždy vysvětlivku a obrázek |
| 6 | Výsledek se aktualizuje průběžně, ne až po tlačítku |
| 7 | Rozpracovaná práce se ukládá sama |

### Vysvětlivky pojmů

Každý odborný pojem (nároží, úžlabí, polovalba, mansarda, valbový štít)
má u sebe otazník, pod kterým je jedna věta a **obrázek**. Vysvětlivky
jsou součástí překladů, takže fungují ve všech třech jazycích.

---

## 7. Ověření správnosti

Profesionální nástroj musí být prokazatelně správný. Vrstvy ověření:

1. **Golden-file testy** — ručně spočítané střechy, každý typ z §4.1.
2. **Porovnání s Pythonem** — všech ~90 testů z desktopové verze musí dát identická
   čísla. Brána kvality; bez ní se nepokračuje.
3. **Kontrola invariantů** (§3.4) po **každém** výpočtu, i v produkci.
4. **Fuzz testy** — náhodné polygony, u každého se ověří invarianty.
5. **Property-based testy** — např. plocha valbové > plocha půdorysu pro
   každý sklon; zvýšení sklonu nikdy nesníží plochu.
6. **Kontrolní příklady z praxe** — pár skutečných zaměřených střech
   s papírově ověřenými výměrami.

---

## 8. Dopad na plán dodávek

Oproti [SPEC.md](SPEC.md) §8 se mění fáze 1 a přidávají fáze 5 a 7.

| Fáze | Obsah | Změna |
|---|---|---|
| 1a | Model střechy (vrstva 2): roviny, řešič, klasifikace hran, invarianty | **nové** |
| 1b | Šablony střech (generátor A) — všech 12 | **nové** |
| 1c | Nevážený skeleton — přenos z Pythonu, brána kvality | beze změny |
| 1d | Výměry (vrstva 3) | rozšířeno o `wall_abutment` |
| 2–4 | Editor, knihovna, 3D, spolupráce | beze změny |
| 5a | **Vážený skeleton** — sklon a výška okapu na hranu | **nové** |
| 5b | **Vikýře** — 5 typů | **nové** |
| 5c | **Ruční úprava roviny** | **nové** |
| 5d | **Slučování sousedících střech** | **nové** |
| 6 | MCP server | beze změny |
| 7 | Materiálový výkaz, otvory, obloukové tvary | **nové** |

**Odhad navíc:** zhruba 6–8 týdnů proti původnímu plánu. Fáze 1a je ale
z velké části práce, která by se stejně musela udělat — jen je teď udělaná
pořádně a jednou, místo aby se k ní přilepovaly výjimky.

---

## 9. Co zůstává mimo rozsah

- Výpočet krovu, krokví a statiky (to dělá Dietrich's / SEMA, jiná liga)
- Fotogrammetrie a měření z leteckých snímků (EagleView)
- Tepelné a vlhkostní posouzení skladby
- Obloukové a zborcené plochy nad rámec `barrel` a volského oka
- Napojení na skladové a fakturační systémy

---

## Zdroje

- [Held, Palfrader — Straight Skeletons with Additive and Multiplicative Weights](https://arxiv.org/abs/1604.03362) — matematický základ pro sklon a výšku okapu na hranu
- [AppliCad Roof Wizard — 3D modelovací proces](https://www.applicad.com/3-d-roof-model-process/) — typy vikýřů, více výšek okapů
- [Chief Architect — ruční tvorba střešních rovin a základny](https://www.chiefarchitect.com/support/article/KB-00441/creating-hip-and-gable-roofs-manually.html) — model „základna + sklon", ruční úprava
- [Chief Architect — sklon jednotlivé roviny](https://www.chiefarchitect.com/support/article/KB-00045/changing-the-pitch-of-a-single-automatic-roof-plane.html)
- [Dietrich's — Dachausmittlung a zadávání vikýřů](https://blog.dietrichs.de/2022/08/25/dachgauben-eingabe-einfach-gemacht/)
- [Rathscheck — typologie vikýřů](https://www.rathscheck.de/magazin/welche-gaubenart-passt-zu-meinem-dach/)
- [GAF QuickMeasure — vzor měřicí zprávy](https://www.gaf.com/en-us/document-library/documents/brochures-&-literature/quick_measure_sample_roof_report.pdf) — rozpad délek podle typu hrany
- [1ESX — jak číst měřicí zprávu](https://www.1esx.com/how-to-read-a-roof-measurement-report-a-step-by-step-guide-for-contractors/) — definice okap/krajová/hřeben/nároží/úžlabí, oplechování stěny
- [Roof Waste Factor Calculator](https://smartroofingcalculator.com/waste/) — hodnoty prořezu podle členitosti
