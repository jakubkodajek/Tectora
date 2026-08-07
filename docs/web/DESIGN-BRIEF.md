# Tectora — zadání pro Claude Design

> Tenhle text je připravený k vložení do Claude Design. Je psaný jako
> souvislé zadání pro designéra — ne jako technická dokumentace.

---

## Zadání

Navrhni kompletní vizuální design webové aplikace **Tectora** — profesionálního
kalkulátoru střech.

### Co aplikace dělá

Pokrývač, klempíř nebo projektant si na plátně nakreslí půdorys budovy,
označí, které hrany jsou okapy a které štíty, nastaví sklon střechy — a Tectora
mu spočítá přesné výměry: plochu střechy, délku hřebene, nároží, úžlabí, obvod
okapu a délku krajových tašek. Výsledek jde do nabídky pro zákazníka a do
objednávky materiálu.

Aplikace umí i 3D náhled, ukládá zakázky do knihovny, sdílí je s kolegy
a umí se nechat předvyplnit umělou inteligencí z fotky střechy.

### Pro koho je to

**Řemeslníci a technici, hodně z nich přes 50 let.** Nejsou to designéři ani
CAD specialisté. Často pracují ve spěchu, někdy na tabletu přímo na stavbě.
Tohle je nejdůležitější omezení celého návrhu: **musí to být čitelné,
klidné a odpouštějící**. Když si někdo bude muset domýšlet, co která ikona
znamená, návrh selhal.

Zároveň to ale musí vypadat jako **profesionální nástroj**, ne jako hračka.
Uživatel podle výsledků objednává materiál za desetitisíce. Rozhraní má
budit důvěru přesností a pořádkem, ne dekorací.

---

## Principy návrhu

1. **Plátno je hrdina.** Kreslicí plocha zabírá většinu obrazovky. Všechno
   ostatní ji podporuje a ustupuje do pozadí.

2. **Klid místo hustoty.** Žádné panely nacpané ovládacími prvky. Hodně
   prostoru, jasná hierarchie, jeden akcentní tón. Inspirace je spíš dobře
   udělaný moderní nástroj než klasický CAD.

3. **Nikdy ikona bez popisku.** Každé tlačítko má text. Ikona je doplněk,
   ne náhrada. Toto pravidlo nemá výjimku.

4. **Velké terče.** Klikací plochy minimálně 44 × 44 px. Základní písmo
   16 px. Kontrast textu minimálně 4,5 : 1.

5. **Čísla jsou obsah.** Výsledky jsou to, kvůli čemu tu uživatel je. Musí
   být výrazné, zarovnané na desetinnou čárku, vždy s jednotkou, na dvě
   desetinná místa.

6. **Trojjazyčnost.** Rozhraní běží v češtině, slovenštině a angličtině.
   Popisky navrhuj krátké, aby se vešly ve všech třech jazycích — čeština
   bývá o 20–30 % delší než angličtina.

7. **Rozpoznávání místo vybavování.** Uživatel nemusí vědět, že se jeho
   střecha jmenuje „polovalbová". Musí ji poznat podle obrázku. Kdekoliv
   se vybírá z odborných možností, vybírá se z **obrázků**, ne ze seznamu
   názvů.

8. **Složitost se odhaluje postupně.** Aplikace umí velmi hodně, ale
   naráz ukazuje málo. Podrobnosti níže.

---

## Značka — hotová, prosím nenavrhuj znovu

Logo Tectora už existuje. Soubory jsou v [`assets/brand/`](../../assets/brand/),
popis použití v [`assets/brand/README.md`](../../assets/brand/README.md).
**Nenavrhuj nové logo ani jeho varianty — použij dodané.**

**Symbol** je plná krokev: vodorovná příčka nese hřeben, tělo se pod ní
rozbíhá do dvou krokví. Poměr 100 : 79, bez přechodů a stínů.

| Kde | Soubor |
|---|---|
| Hlavička aplikace | `tectora-logo-horizontal.svg` |
| Úzké prostory, mobil | `tectora-mark-blue.svg` |
| Favicon | `tectora-favicon-solid.svg` |
| Ikona aplikace / PWA | `tectora-icon-512.svg` |
| Tmavý motiv | `tectora-mark-white.svg`, `tectora-logo-horizontal-white.svg` |
| Tištěný výkaz, PDF nabídka | `tectora-logo-horizontal-black.svg` |

**Barvy značky jsou závazné a shodují se s paletou aplikace:**

| Prvek | HEX |
|---|---|
| Tectora modrá (akcent) | `#2563EB` |
| Červená hřebene | `#E11D48` |
| Inkoust (text) | `#0F1419` |

Modrá je zároveň akcentní barva rozhraní, takže logo a tlačítka drží pohromadě.

**Písmo názvu je Archivo Semibold** (verzálky, proklad 0,08 em). Nabízí se
použít Archivo i pro nadpisy rozhraní — zvaž to a doporuč, jestli je pro
delší texty a číselné hodnoty dost čitelné, nebo je lepší párovat ho
s jiným písmem pro běžný text.

**Ochranná zóna** je 1 X ze všech stran, kde X = výška příčky symbolu.
Minimální velikosti: symbol 16 px, vodorovná sestava 96 px, stohovaná 72 px.

---

## Tři úrovně ovládání — nejdůležitější část zadání

Aplikace umí namodelovat opravdu libovolnou střechu, včetně různých sklonů
na každé straně, různých výšek okapů, vikýřů a ručních úprav jednotlivých
rovin. Kdyby se tohle ukázalo najednou, byl by z toho nepoužitelný CAD.

Řešení jsou **tři úrovně, mezi kterými se nepřepíná — plynule přecházejí
do sebe.** Navrhni je tak, aby uživatel ani nepoznal, že nějaké úrovně existují.

### Úroveň 1 — Galerie tvarů (výchozí, cíl 30 sekund)

Po kliknutí na „Nová zakázka" se **neotevře prázdné plátno**, ale
**obrázková galerie tvarů střech**. Dvanáct dlaždic, na každé jednoduchý
izometrický obrázek střechy a pod ním název: Pultová, Sedlová, Valbová,
Polovalbová, Stanová, Valbová se štítem, Mansardová, Lámaná, Motýlková,
Pilová, Věžová, Plochá.

Uživatel klikne na tvar, který vypadá jako jeho střecha, vyplní **tři čísla**
(délka, šířka, sklon) a hned vidí výsledek. Konec.

Tohle je nejdůležitější obrazovka celé aplikace pro cílovou skupinu.
Věnuj obrázkům střech skutečnou péči — musí být na první pohled rozlišitelné
a musí být poznat i v malé velikosti. Doporučuju jednotný izometrický pohled,
jednu barvu střechy, decentní stěny.

Dole odkaz **„Můj tvar tu není — nakreslím ho"** → úroveň 2.

### Úroveň 2 — Kreslení půdorysu

Plátno, jak je popsané níže. Uživatel nakreslí obrys, označí okapy a štíty,
zadá sklon.

Z úrovně 1 se sem dá přejít tlačítkem **„Upravit tvar"**, které převede
šablonu na nakreslený půdorys. **Nic se neztratí, nic se nepřepíná** —
jen se objeví plátno s už hotovým obrysem.

### Úroveň 3 — Pokročilé (skryté, dokud nejsou potřeba)

Zpřístupní se **kliknutím na konkrétní prvek** střechy, nikdy ne přes
„expertní režim" nebo nastavení:

- Klik na **hranu** → malý vyskakovací panel: sklon a výška okapu **jen této
  hrany**
- Klik na **střešní rovinu** → sklon roviny, materiál, „Přidat vikýř",
  „Přidat otvor"
- Klik na **vikýř** → jeho typ a rozměry
- „Upravit rovinu ručně" v menu Pokročilé

Navrhni pro to **vyskakovací panely u prvku** (popover), ne dialogy uprostřed
obrazovky ani další sloupec v panelu. Uživatel má pořád vidět, čeho se změna
týká.

**Vizuální pravidlo:** dokud mají všechny hrany stejný sklon, vypadají stejně.
Jakmile uživatel jednu změní, musí to být **na plátně vidět** — jinak neví,
že má střechu s různými sklony. Navrhni, jak to odlišit nenápadně, ale
jednoznačně.

### Vysvětlivky pojmů

U každého odborného pojmu (nároží, úžlabí, polovalba, mansarda, prořez) je
otazník. Pod ním jedna věta a **obrázek**. Navrhni, jak taková vysvětlivka
vypadá.

---

## Obrazovky k navržení

### 1. Přihlášení

Jednoduchá stránka: logo Tectora, krátká věta o tom, co aplikace dělá,
a jediné tlačítko **„Přihlásit se přes Google"**. Žádná hesla, žádná
registrace, žádný formulář. Na pozadí decentní vizuál střešní geometrie.

### 2. Úvodní stránka — knihovna zakázek

Vstupní obrazovka po přihlášení.

**Hlavička:** logo Tectora vlevo, uprostřed vyhledávací pole, vpravo
přepínač organizace, avatar uživatele a nastavení.

**Přepínač pohledu:** Moje zakázky · Zakázky organizace · Sdíleno se mnou.

**Hlavní plocha:** velká karta **„Nová zakázka"** s výrazným plusem, za ní
mřížka karet uložených zakázek.

**Karta zakázky obsahuje:**
- Miniaturu půdorysu — tenká kresba obrysu střechy včetně osnovy. Tohle je
  hlavní rozpoznávací prvek, uživatel poznává zakázky podle tvaru.
- Název zakázky (výrazně)
- Lokalitu a datum poslední úpravy (potichu)
- Celkovou plochu v m² — klíčové číslo, zvýrazněné
- Avatar toho, kdo naposledy měnil, pokud je zakázka sdílená
- Tlačítko „⋮" v rohu

**Menu pod „⋮":** Otevřít · Přejmenovat · Upravit údaje · Duplikovat ·
Sdílet · Smazat. Smazat je vizuálně oddělené a červené.

**Prázdný stav:** vlídná ilustrace střechy, nadpis „Zatím žádné zakázky"
a výzva k prvnímu kroku.

### 3. Editor — hlavní obrazovka

Tohle je srdce aplikace. Navrhni ji nejpečlivěji.

**Rozvržení shora dolů:**

**Horní lišta:** tlačítko „‹ Zpět" · název zakázky (editovatelný přímo
kliknutím) · indikátor uloženo/neuloženo · avatary spolupracujících ·
tlačítko Sdílet · nastavení.

**Lišta nástrojů:** maximálně sedm prvků.
- Čtyři nástroje jako přepínače (vždy je aktivní právě jeden):
  **Kreslit** · **Upravit body** · **Okapy a štíty** · **Sklon plochy**
- Tlačítko **„+ Nová stavba"**
- Šipky **zpět** a **vpřed** (undo/redo)
- Vpravo: segmentovaný přepínač **2D | 3D** a výrazné primární tlačítko
  **„▶ Provést výpočet"**

**Plátno (většina plochy):** viz samostatná kapitola níže.

**Pravý panel (asi 320 px, rolovatelný):** tři sekce oddělené jemnou linkou.

- **ZAKÁZKA** — Název, Lokalita (pole s našeptávačem), Poznámka
- **PARAMETRY** — Sklon (1–89°, s tlačítky − a +), Výška stěn (m),
  Výška budovy nad terénem (m), Přesah okapu (m), Polovalba (m),
  Sklon zadní strany (nepovinný), a **odznak s typem střechy**, který se
  sám rozpozná (Sedlová, Valbová, Stanová, Pultová, Polovalbová, Obecná)
- **VÝSLEDKY** — sedm řádků v odsazeném bloku:
  Plocha · Délka hřebene · Nároží (počet a metry) · Úžlabí (počet a metry) ·
  Okap · Krajová L · Krajová P
- Dole tlačítka **Uložit** (plné) a **Export** (obrysové)

**Stavový řádek dole:** souřadnice kurzoru v metrech · jednotky ·
a vpravo **přesné zadávání** — pole pro délku a čtyři směrové šipky,
kterými se přidá další bod přesně o zadanou vzdálenost.

### 4. Plátno — vizuální jazyk geometrie

Nejdůležitější část návrhu. Potřebuju od tebe přesné vizuální řešení:

**Mřížka:** tři úrovně důrazu — jemná po 0,5 m, výraznější po 1 m,
nejsilnější po 5 m. Musí být čitelná, ale nesmí konkurovat kresbě.

**Půdorys:** tenká plná čára. Uzly jako uchopitelné kroužky, které při
najetí myší zvýrazní.

**Typy hran barevně:** okap modře `#2563eb`, štít oranžově `#ea580c`.

**Osnova střechy po výpočtu:**
- Hřeben — červená `#e11d48`
- Nároží — fialová `#9333ea`
- Úžlabí — tyrkysová `#0d9488`

**Legenda** v rohu plátna: Hřeben · Nároží · Úžlabí · Okap · Štít.

**Popisky přímo v kresbě:** délky hran půdorysu, délky prvků osnovy
a plochy jednotlivých střešních rovin. Tady je hlavní designérská výzva —
popisků je hodně a nesmí se překrývat ani zaplevelit kresbu. Navrhni,
jak je odlišit hierarchií (velikost, sytost, pozadí) a kdy je skrýt.

**Více budov:** aktivní budova je plně sytá, ostatní ztlumené. Aktivní
musí být poznat na první pohled.

**Kreslení v průběhu:** čára od posledního bodu ke kurzoru, u ní živá
délka. Když se kurzor blíží prvnímu bodu, ten se zvýrazní jako „tady
uzavřeš".

### 5. Editor — 3D náhled

Stejné rozvržení, jen místo plátna 3D model. Světlé pozadí, střešní roviny
v neutrálním odstínu s měkkým stínováním, hrany barevně podle stejné legendy.
Domy mají stěny podle zadané výšky. Ovládání: otáčení tažením, zoom kolečkem,
tlačítko na reset pohledu a rychlé pohledy shora / zepředu / zboku.

### 6. Sdílení

Panel nebo dialog: pole pro zadání e-mailu, seznam lidí, kteří už přístup
mají, u každého přepínač **Může prohlížet / Může upravovat** a možnost
odebrat. Členové organizace se našeptávají.

### 7. Organizace

Nastavení organizace: název, logo, e-mailová doména, seznam členů s rolemi
(Vlastník, Admin, Člen), tlačítko na pozvání dalšího člověka.

### 8. Nastavení

Jazyk (Čeština · Slovenčina · English), motiv (Světlý · Tmavý · Podle
systému), profil, odhlášení.

### 9. Živá aktualizace z AI

Když zakázku změní Claude přes MCP, ukaž **jemné, neděsivé** upozornění:
proužek nahoře nebo plovoucí lišta ve smyslu „Aktualizováno umělou
inteligencí" s tlačítkem **Vrátit zpět**. Změněné části geometrie na chvíli
zvýrazni, ať uživatel vidí, co se stalo. Rozhodně žádný modální dialog
uprostřed práce.

---

## Stavy, které potřebuju navrhnout

1. **Galerie tvarů střech** — dvanáct dlaždic s obrázky
2. **Rychlý výpočet ze šablony** — tři čísla a výsledek
3. Úvodní stránka — prázdná i plná
4. Karta zakázky s rozbaleným menu „⋮"
5. Editor — prázdné plátno s výzvou k prvnímu kroku
6. Editor — během kreslení (rozkreslený polygon)
7. Editor — po výpočtu (osnova a vyplněné výsledky)
8. Editor — více budov, jedna aktivní
9. **Vyskakovací panel u hrany** — sklon a výška okapu této hrany
10. **Vyskakovací panel u roviny** — sklon, materiál, přidat vikýř / otvor
11. **Střecha s vikýřem** ve 2D i 3D
12. **Střecha s různými sklony** — jak je odlišení vidět
13. 3D náhled
14. Našeptávač lokality rozbalený
15. **Vysvětlivka odborného pojmu** s obrázkem
16. **Materiálový výkaz** s nastavením prořezu
17. Chybová hláška (neplatný tvar) — nenásilná, s návodem co udělat
18. Panel sdílení
19. Živá aktualizace z AI
20. Načítací stavy (kostry místo spinnerů)
21. Vše ve světlém i **tmavém** motivu

---

## Vizuální systém

**Barvy:** neutrální šedá základna a jeden akcentní tón. Akcent je
**modrá `#2563EB`** a je **daný značkou** — logo na něm stojí, takže ho
neměň. Navrhni k němu odstíny pro stavy (najetí, stisknutí, zakázáno)
a ověř, že drží kontrast v obou motivech.

**Barvy střešních prvků jsou dané a nemění se s motivem:**
hřeben `#e11d48` · nároží `#9333ea` · úžlabí `#0d9488` · okap `#2563eb` ·
štít `#ea580c`. Ověř, že fungují i na tmavém pozadí, a případně navrhni
tmavou variantu.

**Typografie:** bezpatkové, výborně čitelné. Čísla ideálně s pevnou šířkou
znaků, aby se výsledky zarovnaly pod sebou. Základní velikost 16 px.
Značka používá **Archivo Semibold** — zvaž, jestli ho použít i pro nadpisy
rozhraní, nebo ho párovat s jiným písmem pro běžný text a čísla.

**Ikony:** jednoduché čárové, konzistentní tloušťka, **vždy s textem**.

**Zaoblení a stíny:** jemné. Aplikace má působit přesně, ne nabubřele.

**Tón:** věcný, přímý, srozumitelný. Žádné žertování, žádný marketingový
jazyk. „Nejprve nakreslete půdorys." — takhle.

---

## Co nedělat

- Žádnou lištu se čtyřiceti ikonami, kde nikdo neví, co dělají
- Žádné modální dialogy tam, kde stačí panel
- Žádné jednotky kromě metrů, m² a stupňů
- Žádné mizející oznámení dřív než za pět sekund
- Žádné funkce mimo rozsah (vikýře, komíny, materiály)
- Žádný text menší než 14 px
- Žádnou ikonu bez popisku

---

## Co od návrhu chci

1. Všechny obrazovky a stavy ze seznamu výše
2. Světlý i tmavý motiv
3. Paletu barev navazující na akcent značky `#2563EB`, typografickou škálu
   a sadu ikon (logo už navrhovat nemusíš — je hotové)
4. Knihovnu komponent (tlačítka, pole, karty, panely, odznaky, hlášky,
   vyskakovací panely)
5. Detailní řešení plátna — mřížka, hrany, osnova, popisky, legenda
6. **Sadu dvanácti obrázků tvarů střech** pro galerii — jednotný izometrický
   styl, rozlišitelné i v malém
7. Návrh, jak přesně vypadá karta zakázky s miniaturou půdorysu
8. Responzivní chování pro tablet
