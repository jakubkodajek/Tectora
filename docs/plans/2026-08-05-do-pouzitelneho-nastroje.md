# Z demonstrace nástrojem

**Datum:** 5. srpna 2026
**Východisko:** jádro a backend hotové a ověřené, rozhraní je zatím ukázka
**Cíl:** aplikace, kterou jde dát pokrývači do ruky

---

## Kde stojíme

Hotové a ověřené:

- **Výpočetní jádro** — 133 testů, 10 000 náhodných půdorysů, nula špatných čísel
- **Backend** — schéma, oprávnění, organizace, sdílení, historie verzí
- **MCP server** — 7 nástrojů, stdio i bezstavové HTTP
- **CI** — čtyři paralelní práce, deploy připravený a čekající na tajemství

Nehotové:

- **Rozhraní backend nikdy nezavolá.** Editor neukládá a ignoruje `?project=`
  v URL. Tlačítka Export a Sdílet nedělají nic. Menu na kartě je vykreslené
  bez obsluhy.
- Editor má 3 z 21 funkcí plátna ze specifikace.
- Vikýře mají matematiku, ale nejsou napojené na výměry.
- Galerie nabízí 14 tvarů, jádro umí 4.

## Jak je plán seřazený

Podle jednoho pravidla: **co nejdřív brání pokrývači něco odvést.**

Nejdřív se zavře smyčka (bez ukládání je všechno ostatní jedno), pak se
přestane lhát v galerii, pak se z editoru stane nástroj. Teprve potom
schopnosti navíc. Export je poslední — je to nejvíc vidět, ale nejmíň to
brání práci; kdo potřebuje čísla dnes, opíše si je z panelu.

Každá etapa končí něčím, co jde ukázat. Žádná nekončí ve stavu „rozpracováno".

---

## Etapa 1 — Zavřít smyčku ✅

> Bez tohohle je všechno ostatní bezpředmětné.

**Hotovo 5. srpna 2026.** Audit a nálezy jsou na konci téhle etapy.

**Co se udělá**

- Editor přečte `?project=<id>` z URL a zakázku načte (`getProjectAction`)
- Tlačítko **Uložit** ukládá geometrii i výsledky (`saveProjectAction`)
- Automatické ukládání s odkladem ~2 s po změně, s indikací stavu
  („Ukládám…" / „Uloženo v 14:32")
- Menu na kartě se napojí: Přejmenovat, Duplikovat, Smazat s potvrzením
- Úprava metadat: název, poznámka, lokalita jako prostý text
- **Nasazení**: databáze na Neonu, klíče ke Googlu, projekt na Vercelu,
  tři tajemství do GitHubu

**Hotovo, když**

Nakreslím střechu, zavřu prohlížeč, otevřu ho na jiném počítači, přihlásím
se Googlem a mám ji tam. Kartu přejmenuju, duplikuju a smažu.

**Pozor na**

Automatické ukládání nesmí zapisovat verzi při každém pohnutí bodem —
historie by se zaplevelila. Verze jen když se geometrie ustálí, nebo při
ručním uložení. (`updateProject` už verzi zapisuje jen při změně `data`,
takže stačí neposílat `data`, když se mění jen název.)

### Audit etapy 1

Postaveno: sdílený datový kontrakt v jádře (`project-data.ts`), načtení
zakázky z `?project=`, ruční i automatické ukládání s viditelným stavem,
funkční menu na kartě, úprava metadat. **57 nových testů** — 18 na kontrakt,
24 na oprávnění, 15 na cestu, kterou jde editor.

Čtyři chyby, které se daly najít jen během proti skutečné databázi:

| Nález | Proč to nikdo neviděl dřív |
|---|---|
| Auth.js neumí přečíst typ databáze přes Proxy | Bez databáze se adaptér vůbec nepředával |
| Aplikace šla natvrdo jen na Neon HTTP | Jiný Postgres nikdo nezkusil |
| Připravené dotazy padají za poolerem | Neon je nepoužívá |
| Vkládání a úprava měřily dvojími hodinami | Přejmenování nespolehlivě vyneslo zakázku nahoru |

Kontrakt mezi aplikací a MCP měl navíc **česká jména polí** (`nazev`,
`vymery`). Fungovalo to, protože si obě strany odpovídaly, ale je to kód —
srovnáno do angličtiny.

**Co ověřené není:** kolečko v prohlížeči od nakreslení po znovuotevření.
Přihlášení potřebuje buď klíče ke Googlu, nebo cookie sezení, a zápis cookie
v testovacím panelu nepřežije navigaci. Mezera je zúžená testem, který jde
**stejnou cestou jako editor** — serverová akce → oprávnění → databáze —,
takže nepokrytá zůstává jen vazba Reactu na tu akci.

---

## Etapa 2 — Přestat slibovat, co neumíme ✅

> Malá etapa, velký rozdíl v důvěryhodnosti.

**Hotovo 5. srpna 2026.** Audit je na konci etapy.

**Co se udělá**

- Buď doplnit do jádra mansardu, lámanou, motýlkovou, pilovou a věžovou,
  **nebo** je z galerie odebrat a vrátit, až budou
- Rozhodnout se dá i napůl: ponechat je viditelné se štítkem „připravujeme"
  a nepustit na ně proklik
- Založit **testy webu** — dosud nula. Vitest + Testing Library, začít
  u toho, co se právě napojilo v etapě 1

**Hotovo, když**

Na žádný tvar v galerii nejde kliknout a dostat chybu. `npm run ci` pouští
i testy webu.

**Doporučení**

Odebrat, ne doplnit. Pět nových šablon je práce na dny a nikdo si je zatím
nevyžádal; lhaní v galerii stojí důvěru hned.

### Audit etapy 2

**Doplnil jsem je, ne odebral.** Doporučení v plánu počítalo s tím, že každá
šablona znamená novou geometrickou simulaci. Ukázalo se, že ne: všech osm jde
napsat **přesným uzavřeným vzorcem**, protože jsou to pravidelné tvary.
Odvození je u každé v komentáři — číslo, které nikdo neumí znovu odvodit, je
číslo, kterému nejde věřit.

| Šablona | Parametry navíc | Klíčové odvození |
|---|---|---|
| Plochá | — | Jedna rovina, atika kolem dokola, žádná krajová hrana |
| Motýlková | — | Sedlová obráceně: uprostřed úžlabí, ne hřeben |
| Polovalbová | hloubka polovalby | Štítová stěna do výšky (W/2−d)·tg θ, nad ní valba o půdorysu d² |
| Valbová se štítem | hloubka valby | Valba je lichoběžník dd·(W−dd), nad ní svislý štít |
| Mansardová | šířka spodní, sklon horní | Horní část je běžná valba nad obdélníkem (L−2b)×(W−2b) |
| Lámaná | šířka spodní, sklon horní | Jako mansardová, ale se štíty místo valeb |
| Pilová | počet polí | Plocha na počtu polí nezávisí, prosklení taky ne |
| Věžová | počet stran | Pravidelný n-úhelník; při 360 stranách vyjde kužel |

Přibyly dvě veličiny, které dřív neměly kam: **zlom** u mansardové a lámané
(potřebuje oplechování) a **plocha svislého prosklení** u pilové, což je celý
smysl toho tvaru.

Parametry navíc **deklaruje jádro**, ne formulář — jinak by se rozešly.
Rozhraní si k nim přidá jen české popisky.

**Ověření:** 35 testů v jádře proti ručně odvozeným hodnotám, plus limitní
zkoušky (polovalba s nulovou hloubkou = sedlová, s plnou = valbová; věžová
o 360 stranách = kužel). V aplikaci 61 testů, které proženou **každý tvar
z galerie** jádrem s hodnotami, se kterými se formulář otevírá — přesně ta
kontrola, která by původní rozpor odhalila.

**Cestou opraveno:** u čtvercových tvarů se výchozí délka a šířka rozcházely
(12 × 8), přičemž pole šířky je zamčené — rozpor by nešlo odstranit a výpočet
by tiše použil menší z nich.

---

## Etapa 3 — Editor jako nástroj ✅

> Devatenáct chybějících funkcí plátna, seřazených podle toho, jak často
> chybí při běžné práci.

**Hotovo 5. srpna 2026.** Audit je na konci etapy.

**Co se udělá**

1. **Undo / redo** + Ctrl+Z / Ctrl+Y — nejcitelnější chybějící věc.
   Tažení uzlu = jeden krok, ne krok za pixel (E-5).
2. **Zoom** kolečkem a tlačítky, **posun plátna** pravým tlačítkem (E-15, E-16)
3. **Editovatelné délky hran** — klik na popisek otevře pole (E-11)
4. **Přesné zadávání** — délka + směrová šipka přidá bod (E-12)
5. **Živá délka** rozkreslené hrany během tažení (E-3)
6. **Vyskakovací panel u hrany** — sklon a výška okapu té hrany (P-9, P-10).
   Jádro to už umí, jen se to nedá zadat.
7. **Vyskakovací panel u roviny** — sklon roviny (E-10, P-8)
8. **Automatický návrat** neplatného štítu na okap po editaci, s upozorněním (E-9)

**Hotovo, když**

Nakreslím L-dům podle výkresu: body naklikám hrubě, pak srovnám přesnými
délkami, přední rovině dám 35° a zadní 25°, a když se spletu, vrátím to.

**Pozor na**

Sklon na hranu už v jádře funguje a je otestovaný. Tady jde čistě o zadávání
— nesmí se přitom omylem obejít validace, kterou jádro dělá.

### Audit etapy 3

Hotovo všech osm bodů: undo/redo se zkratkami, zoom ke kurzoru, posun plátna
pravým tlačítkem, editovatelné délky hran, přesné zadávání, živá délka během
kreslení, panely u hrany i roviny se sklonem, automatický návrat neplatného
štítu.

**Klíčové rozhodnutí u historie.** Tažení bodu musí být *jeden* krok zpět, ne
krok za pixel. Řeší to dvojice `commit` / `replace`: první pohyb krok otevře,
další ho přepisují. Test to ověřuje na sto pohybech — jedno Ctrl+Z vrátí celé
tažení.

Načtení zakázky historii **maže**, ne přidává. Jinak by šlo krokem zpět
přejít z jedné zakázky do druhé.

**Chyba, kterou odhalilo až klikání v prohlížeči.** Převod kliknutí na
souřadnice plátna počítal poměr ze šířky prvku, jenže `preserveAspectRatio`
vloží viewBox s okrajem. Kliknutí proto dopadala vedle — u uzavírání obrysu
to znamenalo, že kliknutí na první bod přidalo pátý. Opraveno přes vlastní
transformaci SVG (`getScreenCTM`), která okraj i měřítko řeší sama.

Typová kontrola ani testy by to nenašly; bylo potřeba doopravdy kliknout.

**Automatický návrat štítu** stojí na úvaze, že střecha má větší cenu než
nastavení štítu. Když úprava štít zneplatní, vrátí se na okap a řekne se to —
obojí je jedno Ctrl+Z od původního stavu.

**Ověření:** 22 nových testů (8 na historii, 14 na geometrické úpravy).
V prohlížeči vyzkoušeno: obdélník 12 × 8 nakreslený **přesným zadáním bez
jediného kliknutí do plátna**, krok zpět i vpřed, uzavření obrysu a změna
sklonu jedné hrany na 20°, po které se osnova přepočítala asymetricky.

---

## Etapa 4 — Vikýře doopravdy ✅

> Dnes je hotová matematika, ne funkce.

**Hotovo 5. srpna 2026.**

### Audit etapy 4

`measureRoof` teď vikýře zná. Plocha vikýře se přičte, plocha, kterou zakryl
hostiteli, se odečte, a úžlabí v napojení přibudou do součtu — všechno na
jednom místě, takže je volající nemůže zapomenout ani započítat dvakrát.
`RoofMeasures.dormers` je **rozpis, ne přílepek**: to, co obsahuje, už
v celkových číslech je.

Kontrakt zakázky nese vikýře i sklony hran, takže se ukládají. Zadávají se
klikem na rovinu → panel nabídne pět typů.

Umístění vikýře se počítá v souřadnicích hostitelské roviny: podél její
okapové hrany a proti spádu. Směr „vzhůru" je vnitřní normála hrany, což
platí pro každou rovinu stejně, protože obrys běží proti směru hodinových
ručiček.

**Test, který jsem si napsal špatně:** tři vikýře na pozicích 2, 7 a 12.
Rovina se ale se stoupáním zužuje — ve dvou metrech sahá jen od 2 do 14 —
takže třetí přesahoval a engine ho správně odmítl. Opravil jsem test, ne kód.

**Ověření:** 11 nových testů v jádře (celkem 197), v prohlížeči přidán
sedlový vikýř na rovinu a vykreslen na plátně.

**Co se udělá**

- **Napojit `calculateDormer` do `measureRoof`** — dnes o vikýřích neví.
  Vikýř musí být součástí modelu střechy, ne samostatný výpočet vedle.
- Výměry vikýřů se přičtou k celku: plocha, úžlabí v napojení, oplechování
- Zadávání: klik na rovinu → Přidat vikýř → typ, šířka, hloubka, výška, sklon
- Vykreslení v 2D i 3D

**Hotovo, když**

Přidám na střechu sedlový vikýř a v panelu se plocha zvětší o jeho plochu
mínus to, co zakryl, a přibude úžlabí.

**Pozor na**

`calculateDormer` počítá proti hostitelské rovině a vrací, kolik z ní ubral.
Součet přes víc vikýřů na téže rovině se nesmí odečíst dvakrát, když se
překrývají — stejný problém jako u zastínění budov, kde je to už vyřešené
v `polygon-clip.ts`.

---

## Etapa 5 — Více budov ✅

> Jádro to umí včetně zastínění. Rozhraní o tom neví.

**Co se udělá**

- Zakázka drží pole budov, ne jeden půdorys (M-1)
- „+ Nová stavba", výběr aktivní budovy klikem, ztlumení ostatních (M-2…M-4)
- Vlastní parametry na budovu: sklon, výška stěn, výška budovy, přesah (M-5, M-6)
- Výsledky = součet přes všechny budovy (M-7)
- 3D vykreslí všechny, odznak typu sleduje aktivní (M-8)
- Když se některá budova nespočítá, řekne se to a nezapočítá se (M-9)
- Smazání a pojmenování budovy (M-10, M-11)

**Hotovo, když**

Dům s garáží a věží: věž stíní část hlavní střechy a v součtu se ta plocha
objeví jen jednou.

---

## Etapa 6 — Organizace a sdílení ✅

> Backend je hotový a otestovaný. Chybí obrazovky.

**Co se udělá**

- Založení organizace, seznam členů s rolemi (O-1, O-5)
- Pozvánka e-mailem, přijetí přihlášením (O-3)
- Přepínač organizace v hlavičce (O-6)
- Sdílení zakázky konkrétním lidem: čtení / úpravy (O-8, O-9, O-11)
- Automatické přiřazení podle domény — zapíná vlastník (O-4)
- Sloupec „naposledy změnil" v přehledu (O-12)

**Hotovo, když**

Pozvu kolegu, uvidí zakázky organizace, a jednu svou mu nasdílím na čtení —
změnit ji nesmí.

**Pozor na**

Oprávnění se ověřují v `lib/projects.ts` a nikde jinde. Obrazovky nesmí
začít rozhodovat samy, co kdo smí.

---

## Etapa 7 — Lokalita ✅

**Co se udělá**

- Našeptávač míst přes Nominatim, voláný **přes náš server** — chrání IP
  uživatelů a umožní sdílenou cache (L-1, L-4)
- Uložení názvu i souřadnic (L-2)
- Při výpadku sítě se pole chová jako prostý text (L-3)
- Mapka s pinem u zakázky

**Pozor na**

Nominatim má pravidla: vlastní User-Agent, nejvýš jeden dotaz za sekundu,
cachovat. Porušení znamená zablokování — proto proxy s cache, ne volání
z prohlížeče.

---

## Etapa 8 — Živá aktualizace z MCP ✅

> To, co dělá scénář „pošli Claudovi výkres" dotaženým.

**Co se udělá**

- Server pošle událost přes Server-Sent Events, když se zakázka změní
- Otevřená stránka se do 500 ms překreslí a přepočítá
- Jemná indikace „Aktualizováno z AI" a tlačítko **Vrátit zpět**
- Vrácení využije historii verzí, která už se plní (`viaMcp`)

**Hotovo, když**

Mám otevřenou zakázku, řeknu Claudovi „zvyš sklon na 40°", a stránka se sama
překreslí. Kliknu Vrátit zpět a jsem na původní verzi.

---

## Etapa 9 — Překlady a GDPR ✅

**Co se udělá**

- Vytáhnout všechny texty do slovníků, doplnit slovenštinu a angličtinu (N-1)
- Formátování čísel podle jazyka — desetinná čárka v cs/sk (N-5)
- Nastavení jazyka na profil, ne na prohlížeč (N-3)
- Smazání účtu a všech dat na žádost (A-4)
- Export všech svých dat do JSON (A-5)

**Pozor na**

Hranice jazyků už v projektu je: kód anglicky, texty pro pokrývače česky.
Překlady tuhle hranici nemění, jen z jednoho českého textu udělají tři.
Chybové hlášky z jádra se překládají v `lib/engine-errors.ts` — tam přibudou
další jazyky.

---

## Etapa 10 — 3D na Three.js ✅

> Odchylka od specifikace, kterou je potřeba srovnat.

Dnešní 3D je vlastní softwarový renderer v SVG. Funguje, nemá závislosti
a na jednu střechu stačí. Na zakázku o deseti budovách nejspíš ne, a chybí
mu stíny, ortografické pohledy i export do PNG.

**Co se udělá**

- Přepsat na Three.js přes React Three Fiber (podle specifikace §2.8)
- Ortografické pohledy shora / zepředu / zboku
- Stín podle polohy slunce — souřadnice máme z lokality
- Export náhledu jako PNG
- Reset pohledu (D-4)

**Kdy to dělat**

Až bude zakázka o víc budovách (etapa 5) a bude co vykreslovat. Dřív by se
přepisovalo něco, co zatím stačí.

---

## Etapa 11 — Export ✅

> Poslední. Nejvíc vidět, nejmíň brání práci.

**Co se udělá**

- **XLSX** — totály a rozpis po rovinách, u víc budov sekce na budovu (X-1, X-2)
- **PDF** — výkaz s náhledem střechy (X-5)
- **`.tectora`** — uložení a načtení zakázky jako JSON (X-3)
- **SVG / PNG** 2D osnovy (X-6)
- **CSV** výsledků (X-7)
- Excel šablona pro vstup a import z ní (X-4)

**Pořadí uvnitř etapy**

XLSX první — je to formát, ve kterém pokrývač stejně počítá dál. PDF druhé,
protože to je to, co jde poslat zákazníkovi. Zbytek podle poptávky.

**Pozor na**

Generování běží na serveru, ne v prohlížeči — soubor musí jít poslat odkazem
a MCP nástroj `export_report` má vracet odkaz ke stažení.

---

## Co v plánu záměrně není

- **Otvory** (komíny, střešní okna), **materiálový výkaz s prořezem**,
  **napojení na stěnu**, **ruční úprava roviny** — specifikace je zmiňuje,
  ale žádný pokrývač si je zatím nevyžádal. Až bude aplikace v provozu,
  bude poptávka jasnější než dnešní odhad.
- **OAuth pro MCP** — dnešní tokeny na nosič fungují a mají správná
  oprávnění. Oficiální SDK nejnovější specifikaci ještě neumí, takže
  není proti čemu stavět.

---

## Souhrn

| Etapa | Co přinese |
|---|---|
| 1 | Práce se neztrácí — aplikace jde dát pokrývači |
| 2 | Galerie neslibuje, co neumíme; web má testy |
| 3 | Editor přestane být kreslítko |
| 4 | Vikýře jsou funkce, ne jen matematika |
| 5 | Zakázka o víc budovách |
| 6 | Firmy a sdílení |
| 7 | Lokalita s našeptávačem |
| 8 | Claude mění zakázku a je to hned vidět |
| 9 | Slovenština, angličtina, GDPR |
| 10 | 3D podle specifikace |
| 11 | Export |

Etapa 1 je jediná, která je opravdu blokující. Od etapy 2 dál se dá pořadí
měnit podle toho, co si vyžádá první skutečný uživatel — a to je taky
nejlepší důvod dostat etapu 1 hotovou co nejdřív.

---

## Audit etap 5 až 11

**Etapa 5 — více budov.** Zakázka drží pole budov, lišta s kartami, ostatní
kresleny čárkovaně jako kontext. Panel výsledků ukazuje **projekt, ne
rozpracovanou budovu** — pokrývač objednává na celou zakázku. Budova, která se
nespočítá, se ze součtu vynechá a řekne se to jménem. Zastínění se počítá nad
celým návrhem, ne po budovách, protože je to vlastnost sestavy. 12 testů.

**Etapa 6 — organizace a sdílení.** Obrazovka v Nastavení, sdílení panelem
z editoru. Rozhraní jen *nabízí*, co role dovoluje — nerozhoduje. Skryté
tlačítko je zdvořilost, ne obrana; server odmítne tak jako tak.

**Etapa 7 — lokalita.** Nominatim přes vlastní server: chrání IP uživatelů,
drží limit jeden dotaz za sekundu (fronta, ne jen časovač) a cachuje na den.
Pole je **obyčejný text, který napovídá** — při výpadku sítě se seznam prostě
neukáže a psát jde dál.

**Etapa 8 — živá aktualizace.** SSE proud za stejnou kontrolou oprávnění jako
všechno ostatní. Změna od AI se **nepřepíše sama** — nabídne se. Přepsat
rozdělanou práci pod rukama je způsob, jak o ni přijít. Vědomě je to v paměti
procesu a ztrátové: zmeškaná zpráva stojí zastaralou záložku, trvalá fronta
kvůli překreslení by byla přemrštěná. 7 testů.

**Etapa 9 — hotová.** Export dat a smazání účtu mají 9 testů. Smazání
**odmítne**, dokud je uživatel vlastníkem organizace — její zakázky patří
členům, ne odcházejícímu. Export **neobsahuje otisky tokenů**: otisk ve
staženém souboru je tajemství ve složce Stažené.

Překlady jsou dotažené: čeština, slovenština a angličtina, klíč po klíči
vynucené typem — chybějící překlad je chyba překladu, ne české slovo
v anglickém rozhraní. Spolu se slovy se mění i formát: pokrývač čte
`117,19 m²` a Angličan `117.19 m²`, obojí přes `Intl` ze stejného místa.

Dvě věci se při tom musely obrátit naruby. Editor vracel štíty na okap podle
toho, jestli v chybové hlášce našel slovo „štít" — to by v angličtině tiše
přestalo fungovat, takže `explainEngineError` dnes vrací **kód**, ne větu.
Stejně tak serverové akce: server neví, jaký jazyk si prohlížeč vybral, a tak
vrací kód, který teprve obrazovka vysloví. Kód se navíc **překládá až při
vykreslení** — kdo si uloženou větu zapamatuje ve stavu, ten ji zmrazí
v jazyce, který platil ve chvíli selhání.

Co zůstává v jednom jazyce, a proč: titulky karet v prohlížeči a vygenerované
výkazy vznikají na serveru dřív, než se dá jazyk přečíst z `localStorage`.
Názvy jazyků ve výběru jsou schválně v nich samých — kdo hledá „English",
nenajde „Angličtina".

12 testů na slovníky: stejné klíče, žádná prázdná hodnota a **stejné zástupné
symboly** — anglický překlad, který zapomene `{time}`, je věta s dírou.

**Etapa 11 — export, dokončený.** PDF, XLSX, CSV, SVG a `.tectora`. Tabulka je **pracovní list, ne
obrázek**: čísla jsou čísla a součet je živý vzorec, takže sedí i po úpravě
řádku. Výška hřebene se nesčítá, bere se maximum. Nespočítaná budova se
**pojmenuje**, ne zamlčí. Generuje se na serveru, aby šel odkaz předat z MCP.
Testy si soubor čtou zpátky toutéž knihovnou — soubor, který nikdo neotevře,
je soubor, o kterém nikdo neví, že je rozbitý. 10 testů.

**PDF a SVG přibyly.** Tabulka je pro práci, PDF je pro zákazníka: jedna
stránka A4 na šířku, výkaz nahoře, půdorys pod ním přes celou šířku. Kresba
se počítá jednou v `lib/export-drawing.ts` a obě podoby ji jen zapisují —
dva výkresy, které by o téže střeše tvrdily každý něco jiného, by byly horší
než jeden. Hrany mají barvy podle stejné legendy jako obrazovka, sever je
nahoře a měřítko je **měřítko, ne poměr**: kopírka poměr tiše změní, ale
úsečku změní poctivě.

Čeština si vynutila vlastní písmo. Čtrnáct písem, která má každá čtečka PDF,
neumí „ě", „ř" ani „ů" — z pana Dvořáka by byl „Dvoák" — takže v repozitáři
leží Noto Sans (OFL 1.1) a s ním licence. Vkládá se **celé, ne osekané**:
osekaná varianta z pdf-lib se v některých čtečkách vykreslí jako prázdno,
a soubor, který u nás vypadá dobře a u zákazníka je prázdný, je horší než
soubor o čtvrt megabajtu. Test se písma ptá znak po znaku, protože chybějící
glyf nespadne — jen nic nenakreslí.

14 dalších testů. Ověřeno vykreslením: výkaz se třemi budovami, součty,
poznámka o zastínění, hřebeny červeně, nároží fialově, úžlabí zeleně.

**Etapa 10 — hotová.** Vlastní softwarový renderer v SVG nahradil Three.js
přes React Three Fiber. Důvod nebyl výkon — pár set trojúhelníků nikdy problém
nebyl — ale to, co skutečný renderer umožní: **slunce stojí tam, kde nad tou
obcí stojí**, a stín, který střecha opravdu vrhá. Polohu počítá `lib/sun.ts`
ze zeměpisných souřadnic lokality; když je slunce pod obzorem, zvedne se na
20°, protože silueta není pravdivější obrázek než osvětlený.

Geometrie se v renderu nerozhoduje. `lib/roof-model.ts` z budov udělá
trojúhelníky a **dá se testovat** — WebGL v headless běhu nespustíme, tak to,
co se může pokazit, žije tam, kam test dosáhne. Ušní ořezávání místo vějíře:
plochy ze skeletonu bývají nekonvexní a vějíř by se přes ně přeložil.

Stěny vznikají jedním pravidlem: hrana roviny, která stojí nad půdorysem,
dostane svislý panel dolů k patě. Pod okapem je z toho obdélník, pod štítem
trojúhelník nebo lichoběžník — žádný zvláštní pojem „štítová stěna".

Scéna se nekreslí ve smyčce. Nic se v ní samo nehýbe, takže se překreslí, když
se něco změní, a jinak se nechá být. Zároveň to znamená, že náhled funguje
i v zaškrceném panelu, kde `requestAnimationFrame` netiká.

Ověřeno v prohlížeči: půdorysný pohled dá plný obdélník v poměru 12:8, čelní
pohled střechu nad stěnou, volný pohled odstíněné roviny a vržený stín.
21 testů (12 na model, 9 na slunce).

**Vedlejší nález.** „Upravit tvar" v galerii slibovalo, že se nic neztratí —
a editor `shape`, `l`, `w` ani `p` z adresy vůbec nečetl, takže se otevřel
prázdný. Teď je přenese. Nabízí se ale **jen u tvarů, které nakreslený editor
umí reprodukovat přesně** (valbová, sedlová, stanová) — mansardová má na jedné
straně dva sklony a obecné jádro to nemá jak vyjádřit. 9 testů to hlídá
porovnáním čísel ze šablony a z nakresleného půdorysu na šest desetinných
míst.

---

## Bezpečnostní audit po dokončení etap

Projitá celá cesta od účtu k datům: server actions, MCP API, SSE proud,
export, GDPR. Nálezy — každý má test v `test/audit.test.ts`, který před
opravou selhal:

1. **Pozvánky se nikdy nepoužily.** `acceptPendingInvitations` existovala,
   ale nikdo ji nevolal — pozvaný kolega se po přihlášení členem nestal
   a viděl prázdnou knihovnu. Logika přihlášení (pozvánky + doménové
   pravidlo) se přestěhovala do `organizations.onFirstSignIn`, kam dosáhne
   test; `auth.ts` ji jen volá.
2. **Člen organizace nemohl smazat účet.** Jeho autorství v zakázkách
   organizace (`createdBy`, `changedBy` — ON DELETE RESTRICT) shodilo
   závěrečné DELETE. Řešení: práce v organizaci přežije, přepsaná na
   náhrobní účet (`deleted-account@tectora.invalid`, vzniká líně) — GDPR
   bere z dat člověka, ne zakázky jeho kolegů. Sdílení a pozvánky, které
   rozdal, se přepíší také; kaskáda by je kolegům tiše vzala.
3. **Pozvánky adresované mazanému účtu zůstávaly** — osobní údaj v tabulce
   a tichý návrat do organizací při případné nové registraci. Mažou se.
4. **Seznam sdílení viděl každý s právem číst** — nasdílený „jen čtení"
   mohl sklidit adresy všech ostatních příjemců. Nově jen vlastník.
5. **Update přes MCP mazal poznámku a lokalitu.** „Změň sklon" poslalo
   `note: ''` a `locationName: null` a routa to poslušně zapsala. Nově se
   patchuje jen to, co v požadavku opravdu je; nová lokalita shodí staré
   souřadnice, aby slunce nesvítilo nad špatnou obcí.

Zjednodušení při tom: `actor()` + `guard()` opsané ve dvou souborech →
`lib/action-guard.ts`; obsluha chyb opsaná ve dvou MCP routách →
`lib/mcp-api.ts` (a hlášky anglicky — čte je stroj). Jméno kopie zakázky
posílá klient, který zná jazyk. Mapa architektury pro dalšího programátora
je v `apps/web/README.md`.

10 nových testů, `npm run ci` rc=0 (230 testů).

### Druhé kolo: klasická bezpečnost, ne oprávnění

Projito: injekce, tajemství, hlavičky, vyčerpání zdrojů.

**Co bylo v pořádku.** Všechny dotazy jdou přes parametrizovaný Drizzle —
jediné `sql\`` je statické `clock_timestamp()`. Tři použití
`dangerouslySetInnerHTML` kreslí vlastní statická data (SVG tvarů, bootstrap
motivu), žádný vstup uživatele. Jména souborů v `content-disposition` prochází
`safeName`, které pustí jen `[a-zA-Z0-9 _-]` — CRLF injekce nemá kudy. SVG
export escapuje XML včetně jmen budov. Token má 256 bitů entropie a v databázi
jen otisk; hledá se otiskem, ne porovnáním, takže časový útok nemá co měřit.
`.env` v gitu není, `.env.example` je prázdný. Bez databáze vše padá zavřené.

**Co se dotáhlo:**

1. **Bezpečnostní hlavičky** (`next.config.mjs`): `nosniff`, `X-Frame-Options:
   DENY`, `Referrer-Policy` (id zakázek cestují v URL a nesmí odtékat
   v Refereru), `Permissions-Policy`. Plné CSP schválně ne — Next vkládá
   inline skripty a striktní politika chce nonce; to je samostatná změna,
   ne hlavička, která potichu rozbije hydrataci.
2. **Cache našeptávače měla neomezený růst** — každý dotaz je klíč a
   trpělivý skript by ji krmil, dokud proces nezačne swapovat. Strop 5000,
   nejstarší klíč ven.
3. **MCP API nemělo strop velikosti těla** — route handlery na rozdíl od
   server actions žádný vestavěný limit nemají, jeden požadavek mohl do
   databáze zaparkovat megabajty. Strop 2 MB (413), rozbitý JSON je 400
   místo 500, každé pole těla se typuje před použitím.
4. **Jméno a poznámka zakázky bez stropu** — ořez v úložišti (200 / 10 000
   znaků), jediném místě, kudy zápis vede. Ořez, ne odmítnutí: pokrývač
   s dlouhou poznámkou přijde o ocas, ne o uložení.

Hlavičky i stavové kódy ověřeny curl-em proti běžícímu serveru. 4 nové
testy, `npm run ci` rc=0 (234 testů).
