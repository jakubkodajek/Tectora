<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/tectora-logo-dark.svg">
    <img src="docs/assets/tectora-logo-light.svg" alt="Tectora" width="360">
  </picture>
</p>

<p align="center">
  Návrh a výpočet střech pro pokrývače, na macOS i Windows.
</p>

<p align="center">
  <a href="README.md">English</a> · Čeština
</p>

---

Tectora spočítá střechu z půdorysu budovy. Nakreslíte stěny, u každé stěny
nastavíte střechu (okap nebo štít, sklon, výšku okapu, přesah) a Tectora
sestaví střešní plochy, jejich výměry a délky všech hřebenů, nároží, úžlabí,
okapů a štítů. Výsledky jdou rovnou do nabídky.

Aplikace vznikla pro pokrývačskou firmu TERRAN, kde se podle ní oceňují
střechy.

## Funkce

**Editor střechy**
- Stěny kreslené v půdorysu nebo zadané souřadnicemi a délkami; obdélníky,
  pravidelné mnohoúhelníky, oblouky a zaoblené rohy.
- Typové střechy (sedlová, valbová, polovalbová, pultová, stanová) jedním
  krokem.
- Nastavení střechy u každé stěny: okap nebo štít, sklon, výška okapu,
  přesah, polovalba, zlomy sklonu, priorita, materiál.
- Vikýře sedmi typů, komíny, střešní okna, otvory, věže a věžičky.
- Více budov v jedné zakázce, spojených do jedné střechy.
- Pomocné výpočty sklonu, výšky okapu a přesahu.
- Půdorys a 3D pohled; posun, otočení, zrcadlení a kopie částí; přetahování
  objektů přímo v půdorysu i ve 3D.

**Výsledky a export**
- Výměra každé plochy a podle sklonů, délky čar podle typu, množství podle
  materiálu.
- Rozpis postupu, jak byla každá hodnota spočítána.
- Export výkresu půdorysu s kótami, výměrami a sklony (PDF, SVG) a textový
  seznam pro tabulky.
- Upozornění na střechy, které jsou nejspíš zadané chybně.

**Knihovna zakázek**
- Každá střecha je zakázka se zákazníkem, adresou, stavem (rozpracováno,
  nabídka, objednáno, hotovo), přiloženými výkresy a historií změn.
- Hodnoty, se kterými byla udělána nabídka, zůstávají uložené u zakázky.
- Zakázky jsou běžné soubory `.tectora` ve složce a mezi počítači se
  přenášejí jako balíčky `.tectorajob`.

**Spolupráce s AI**
- Vestavěný [MCP](https://modelcontextprotocol.io) server umožní AI klientovi
  (Claude Desktop, Codex, Antigravity) dělat vše, co umí editor, včetně
  čtení rozměrů z PDF výkresů.
- Otevřená aplikace načte každou změnu, kterou AI uloží, zvýrazní ji
  a nabídne Přijmout nebo Vrátit, takže kolega střechu jen kontroluje.
- Druhá AI relace může hotovou střechu zkontrolovat proti výkresům dřív,
  než se dostane ke kolegovi.

**Obecně**
- Rozhraní v češtině, slovenštině, angličtině a němčině; světlý a tmavý
  vzhled.
- Funguje bez internetu. Když vyjde nová verze, aplikace se sama aktualizuje.

## Instalace

Instalátor pro svůj systém stáhněte z
[Releases](https://github.com/jakubkodajek/Tectora/releases/latest):

| Systém | Soubor |
| --- | --- |
| macOS (Apple silicon i Intel) | `Tectora_universal.dmg` |
| Windows (64bitový) | `Tectora_x64-setup.exe` |

Zakázky se ukládají do `Documents/Tectora`. Jinou složku nastavíte proměnnou
prostředí `TECTORA_PROJECTS_DIR`.

## Připojení AI klienta

V aplikaci otevřete **Připojit AI**. Zobrazí podporované AI aplikace
nainstalované v počítači a každou připojí jedním kliknutím. Po restartu
AI aplikace může otevírat, stavět a kontrolovat zakázky ve vaší knihovně,
zatímco to sledujete v Tectoře.

Server lze spustit i ručně: `Tectora mcp` (nainstalovaná aplikace) nebo
`tectora mcp --dir <složka>` (nástroj pro příkazovou řádku). Nástroje
a postup kontroly popisuje [docs/ai-integration.md](docs/ai-integration.md)
(anglicky).

## Vývoj

Potřebujete Rust 1.97 (pevně daný v `rust-toolchain.toml`), Node.js 22
a [předpoklady pro Tauri 2](https://v2.tauri.app/start/prerequisites/)
pro svůj systém.

```sh
make setup      # instalace závislostí UI
make dev        # spuštění desktopové aplikace
make check      # formátování, lint, všechny testy a build UI (brána CI)
make preview    # UI v prohlížeči nad skutečným jádrem, http://localhost:1430
```

Nástroj pro příkazovou řádku:

```sh
cargo run -p tectora-cli -- calc cesta/k/zakazce.tectora --summary
cargo run -p tectora-cli -- mcp --dir cesta/ke/knihovne
```

### Struktura repozitáře

| Cesta | Obsah |
| --- | --- |
| `crates/tectora-core` | Model střechy, výpočetní jádro, výpočet, množství, exporty, knihovna zakázek, editační operace |
| `crates/tectora-mcp` | MCP server pro AI klienty |
| `crates/tectora-drawing` | Čtení PDF výkresů pro výkresové nástroje MCP |
| `crates/tectora-relay` | Klient pro odesílání hlášení chyb |
| `crates/tectora-cli` | Nástroj pro příkazovou řádku `tectora` |
| `app/` | Desktopová aplikace: Tauri 2 (`src-tauri`), UI ve Svelte 5 (`src`), end-to-end testy (`e2e`) |
| `tests/fixtures` | Referenční výsledky, proti kterým se jádro ověřuje |
| `eval/drawings` | Vyhodnocení střech, které AI postavila z výkresů, proti skutečným nabídkám |
| `integrations/` | Skilly pro AI klienty a skript relé pro hlášení chyb |
| `docs/` | Architektura, schéma souboru, rozhodnutí (`adr/`), postup vydání |

Veškerá logika střech je v `tectora-core`. Aplikace, CLI i MCP server volají
stejné operace, a proto vždy ukazují stejná čísla.

### Další dokumentace (anglicky)

- [Architektura](docs/architecture.md): komponenty, výpočet, tok dat.
- [Ověření jádra](docs/core-verification.md): jak se testuje výpočetní
  jádro.
- [Rozhodnutí o architektuře](docs/adr/).
- [Vydávání verzí](docs/releasing.md): verze, podepsané instalátory,
  aktualizace.
- [Jak přispívat](CONTRIBUTING.md): postup, pravidla a AI agenti.

## Stav

Tectora se v TERRANu běžně používá. Soubory zakázek nesou verzi formátu
a starší soubory se při otevření převedou.

## Licence

Proprietární software. Copyright (c) 2026 Jakub Kodajek, všechna práva
vyhrazena; viz [LICENSE](LICENSE). Právo k užívání se uděluje samostatnou
smlouvou.
