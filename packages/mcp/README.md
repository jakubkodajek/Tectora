# tectora-mcp-server

MCP server pro Tectoru. Dává jazykovému modelu přístup k výpočtu střech
a k vaší knihovně zakázek.

## Proč to je

Pokrývač pošle Claudovi technickou zprávu nebo fotku výkresu. Claude z ní
vyčte rozměry, spočítá výměry a uloží je do zakázky. Otevřená stránka
v prohlížeči se aktualizuje a člověk to jen zkontroluje a odsouhlasí.

## Nástroje

| Nástroj | Token | Co dělá |
|---|---|---|
| `tectora_calculate_from_template` | ne | Výměry ze čtyř základních tvarů a tří rozměrů |
| `tectora_calculate_from_footprint` | ne | Libovolný půdorys — L, T, U, dvory, štíty, sklon na hranu |
| `tectora_calculate_project` | ne | Několik budov včetně zastínění vyšší střechou |
| `tectora_dormer_kinds` | ne | Podporované typy vikýřů |
| `tectora_list_projects` | **ano** | Zakázky z knihovny, se stránkováním a filtrem |
| `tectora_get_project` | **ano** | Jedna zakázka i s geometrií |
| `tectora_export_report` | **ano** | Odkaz na výkaz — PDF, XLSX, CSV, SVG nebo `.tectora` |
| `tectora_save_project` | **ano** | Založí nebo přepíše zakázku, i o několika budovách a s vikýři |

Výpočet běží přímo v serveru nad `@tectora/core`, takže první čtyři nástroje
fungují i bez sítě a bez účtu.

Každý nástroj umí vrátit odpověď jako **markdown** (výchozí) nebo **json** —
volí se parametrem `response_format`. Strukturovaná data chodí navíc vždycky
v `structuredContent`, takže klient nemusí parsovat text.

## Uložení podle výkresu

`tectora_save_project` bere dva tvary vstupu:

**Jednoduchý** — jedna střecha, tři údaje:

```json
{ "name": "Dům Novák", "footprint": [[0,0],[12,0],[12,8],[0,8]], "pitch_deg": 35 }
```

**Úplný** — všechno, co umí editor nakreslit. Tenhle použij, jakmile je na
výkrese víc než holá střecha:

```json
{
  "name": "Dům Novák",
  "buildings": [
    {
      "footprint": [[0,0],[12,0],[12,8],[0,8]],
      "pitch_deg": 35,
      "edge_types": ["eave","gable","eave","gable"],
      "edge_pitches_deg": [35, null, 22, null],
      "wall_height_m": 2.7,
      "eave_height_m": 0,
      "dormers": [
        { "kind": "gable", "face_index": 0, "along_m": 4,
          "width_m": 2, "depth_m": 1.6, "pitch_deg": 40, "front_height_m": 1 }
      ]
    },
    { "footprint": [[20,0],[28,0],[28,6],[20,6]], "pitch_deg": 30,
      "wall_height_m": 2.5, "eave_height_m": 0 }
  ]
}
```

Nástroj vrátí **odkaz do editoru**, takže si zakázku rovnou otevřete a
zkontrolujete. Otevřená stránka se přepočítá sama.

Geometrie se měří **před uložením**, stejnou funkcí (`summariseProject`),
jakou používá editor — číslo v knihovně je tedy totéž číslo, co na obrazovce.
Když jádro tvar odmítne, neuloží se nic a nástroj řekne u které budovy a proč.

## Přenos

Server umí dva přenosy:

| | Kdy |
|---|---|
| **stdio** (výchozí) | Lokálně, server běží jako podproces klienta |
| **bezstavové Streamable HTTP** | Nasazení na serverless nebo edge |

```bash
TECTORA_MCP_TRANSPORT=http PORT=3333 node src/index.ts
```

HTTP režim je **bezstavový**: mezi požadavky se nedrží žádné sezení, každý
požadavek nese všechno potřebné. Server proto může škálovat vodorovně a běžet
tam, kde proces mezi voláními nepřežije. Pro každý požadavek se staví nový
transport — sdílený by nechal srazit identifikátory od různých volajících.

Naslouchá se na `127.0.0.1`, protože lokální server nemá co poslouchat na
všech rozhraních. Nasazení si adresu nastaví přes `TECTORA_MCP_HOST`.

## Nastavení

Token si vygenerujete v Tectoře v **Nastavení → Přístup pro AI**. Ukáže se
jen jednou — v databázi z něj zůstane pouze otisk.

```json
{
  "mcpServers": {
    "tectora": {
      "command": "node",
      "args": ["/cesta/k/Tectora/packages/mcp/src/index.ts"],
      "env": {
        "TECTORA_URL": "https://tectora.cz",
        "TECTORA_TOKEN": "tect_…"
      }
    }
  }
}
```

Bez `TECTORA_TOKEN` server nastartuje taky — jen nástroje pracující
s knihovnou řeknou, kde token vzít.

## Oprávnění

Token platí přesně tolik, co účet, kterému patří. Přístup k zakázce se
ověřuje stejným kódem jako pro člověka (`apps/web/lib/projects.ts`), takže
AI nemá žádné zkratky: na cizí zakázku se nedostane ani když zná její id.

Každá změna přes MCP se zapíše do historie verzí s příznakem `viaMcp`, takže
je poznat, co udělal člověk a co model.

Před uložením se zakázka vždycky spočítá. Geometrie, kterou engine odmítá,
se do knihovny nedostane.

## Vůči specifikaci 2026-07-28

Nová verze specifikace přinesla tři věci. Kde stojíme:

| | Stav |
|---|---|
| **Bezstavový request/response** | ✅ hotovo, viz Přenos výše |
| **OAuth 2.0 / OIDC** | ⬜ zatím tokeny na nosič (bearer) |
| **Rozšíření MCP Apps a MCP Tasks** | ⬜ oficiální TypeScript SDK je zatím neumí |

Oficiální `@modelcontextprotocol/sdk` je ve verzi 1.30.0 a nejnovější
protokol, který zná, je **2025-11-25**. Verzi 2026-07-28 tedy ještě
neimplementuje a bez ručního psaní protokolu na ni cílit nejde. Architektonicky
podstatnou část — bezstavový model — ale SDK umí už teď a server ji používá.

Až SDK novou verzi vydá, zbývá doplnit OAuth. To je práce na straně webové
aplikace: musela by se stát poskytovatelem OAuth, ne jen vydávat tokeny.

## Ověření

```bash
npm run smoke
```

Spustí server jako podproces a mluví s ním přes stdio úplně stejně jako
skutečný klient — nic se nepodstrkuje. Pak ho spustí ještě jednou v HTTP
režimu a ověří, že opravdu nevydává sezení a že druhý nezávislý požadavek
projde bez čehokoliv přeneseného z prvního. Kontroluje jak výsledky výpočtu, tak
to, co vyžaduje [návod na stavbu MCP serverů](https://modelcontextprotocol.io):
předponu v názvech, `title`, podrobné popisy, anotace, `outputSchema`,
striktní vstupy, stránkování a obě podoby odpovědi.

Ověřuje se i to, že anotace **sedí na skutečné chování** — ukládání se hlásí
jako destruktivní a ne read-only, výpočet naopak jako read-only bez přístupu
ven. Vyplnit je naslepo by bylo horší než je nemít.

## Struktura

```
src/
  index.ts          spuštění a volba přenosu
  constants.ts      adresa, token, limity
  client.ts         API klient — timeout a překlad chyb na radu
  format.ts         markdown/json, zkrácení dlouhých odpovědí
  schemas.ts        Zod schémata vstupů i výstupů
  tools/
    calculate.ts    výpočetní nástroje (bez sítě)
    projects.ts     knihovna zakázek (přes token)
  transport.ts      stdio a bezstavové Streamable HTTP
scripts/
  smoke.ts          ověření obou přenosů přes skutečný protokol
```

Poznámka k jazyku: kód i názvy nástrojů jsou anglicky, protože jsou to
rozhraní pro vývojáře a pro model. Česky zůstávají jen texty, které vidí
pokrývač v aplikaci.

## Bezpečnost HTTP přenosu

Server naslouchá na `127.0.0.1` a odmítne požadavek, který se nehlásí ke
známému `Host`, nebo který nese cizí `Origin`. Obojí míří na stejnou věc:
stránka otevřená v prohlížeči se nesmí dostat k lokálnímu serveru, který drží
token do knihovny zakázek. Samotné naslouchání na loopbacku nestačí —
prohlížeč je na loopbacku taky.

| Proměnná | Výchozí | K čemu |
|---|---|---|
| `TECTORA_MCP_ALLOWED_HOSTS` | `localhost`, `127.0.0.1`, `[::1]` (i s portem) | Nasazení pod vlastní doménou |
| `TECTORA_MCP_ALLOWED_ORIGINS` | prázdné | Jen když má server volat opravdová webová stránka |

Obojí hlídá smoke test (`npm run smoke`).

