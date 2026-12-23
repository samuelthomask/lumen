# Lumen v Rustu pro Windows: návrh

Stav: schváleno 2026-12-23.

## Záměr

Lumen jako jedna nativní aplikace: bez webového rozhraní, bez jádra a serveru Stremia, bez Node.js.
Začíná se jen Windows. O macOS a Android TV se rozhodne podle toho, jak tahle verze funguje.

Uživatel v ní používá svoje addony stejně jako v dnešním Lumenu: jednou vloží adresu a výsledky
addonu se pak objevují přímo v aplikaci.

## Co aplikace umí (první verze)

- **Domů:** velký banner, pokračovat ve sledování, řady z katalogu TMDB a z katalogů addonů.
- **Objevit:** film / seriál, katalog, žánr.
- **Hledat:** TMDB a addony, které hledání podporují.
- **Detail:** české texty, plakát, logo, u seriálů sezóny a díly, seznam zdrojů, tlačítko do knihovny.
- **Knihovna** a pozice přehrávání uložené v počítači.
- **Doplňky:** vložit jednu nebo více adres, zapnout / vypnout, změnit pořadí, odebrat, otevřít stránku
  nastavení addonu v prohlížeči. Seznam je po instalaci prázdný.
- **Přehrávač mpv:** ovládací lišta, výběr zvuku a titulků, titulky ze souboru a z addonů, celá obrazovka,
  automatické HDR.
- **Vlastní video:** soubor z disku nebo přímý odkaz.
- Čeština a angličtina, čeština výchozí.

## Co v ní nebude

- Žádný předinstalovaný, doporučený ani předvyplněný addon a žádný vlastní vyhledávač torrentů nebo úložišť.
- Přepsané cizí addony. Logika addonu zůstává na jeho serveru, aplikace se ho jen ptá.
- V první verzi: profily, účet a synchronizace, balíčky addonů na kód, Discord, přímé torrenty
  (zdroj, který má jen `infoHash`, se ukáže jako nepodporovaný), automatické aktualizace.

Selhání by bylo: pomalejší nebo ošklivější než dnešní Lumen, únik adresy addonu do logu, nutnost
instalovat cokoli dalšího.

## Zvažované cesty

1. **Slint + mpv (vybráno).** Nativní rozhraní kreslené grafickou kartou, vzhled se popisuje podobně jako web.
   Nevýhoda: rozhraní se píše celé znovu a skleněné rozmazání se nahradí poloprůhlednými panely.
2. **egui + mpv.** Rychlejší začátek, ale vypadá jako vývojářský nástroj. Vzhled Lumenu by byl boj.
3. **Tauri + dnešní rozhraní.** Nejmíň práce, ale zůstává to web a kód Stremia, což zadání vylučuje.

Volbu udělal Claude, uživatel technickou stránku přenechal.

## Stavba

Nová složka `rust/` (Cargo workspace), současný Lumen se nemění.

| Část | Úkol | Závisí na |
|---|---|---|
| `lumen-addons` | protokol addonů: manifest, catalog, meta, stream, subtitles | HTTP |
| `lumen-catalog` | TMDB: katalogy, hledání, detail, převod na IMDb ID | HTTP |
| `lumen-prefs` | rozpoznání kvality a češtiny, řazení a filtr zdrojů | nic |
| `lumen-store` | SQLite: addony, knihovna, pozice, nastavení | nic |
| `lumen-player` | libmpv a HDR ve Windows | mpv, Windows API |
| `lumen-app` | okna Slint a propojení všeho | všechny výše |

**Průběh přehrání:** detail zjistí IMDb ID → zeptá se souběžně všech zapnutých addonů, které typ a ID
podporují → výsledky přibývají, jak přicházejí → `lumen-prefs` je seřadí → vybraná adresa jde do mpv.

**Addony:** adresa `https://…/manifest.json`, případně `stremio://…`, která se převede na `https://`.
Dotazy mají tvar `/{resource}/{type}/{id}.json`. Díl seriálu má ID `tt…:sezóna:díl`. HTTP hlavičky,
které addon u zdroje předepíše (`behaviorHints.proxyHeaders`), dostane mpv.

**Přehrávač:** mpv kreslí do vlastního okna (`wid`, d3d11), aby fungovalo HDR a hardwarové dekódování.
Ovládání je druhé, průhledné okno Slint nad ním. Tohle je největší technické riziko, proto se
vyzkouší jako první krok.

**HDR:** stejná pravidla jako v `shell/src/main.cpp`: zapnout jen v celé obrazovce u HDR videa, potom vrátit
a po pádu obnovit při dalším startu.

## Chyby a soukromí

- Addon neodpoví do 15 s nebo vrátí nesmysl: ostatní běží dál a u něj je krátká hláška.
- Adresa addonu může obsahovat osobní klíč. Ukládá se šifrovaně přes Windows DPAPI a nikdy není v logu,
  hlášce ani repozitáři; ukazuje se jen název addonu.
- Klíč TMDB se zadává v Nastavení (uloží se šifrovaně), nebo při sestavení proměnnou `LUMEN_TMDB_KEY`. Bez něj fungují jen katalogy addonů.

## Testy

- Každá knihovna má testy proti místnímu testovacímu serveru, ne proti skutečným addonům.
- `rust-anything` porovná `lumen-prefs` s dnešním `web/src/common/streamPrefs.js` na stejných vstupech.
- Sestavení a testy běží v GitHub Actions na Windows. Obraz, zvuk a HDR musí ověřit člověk na svém počítači.

## Licence

Nový kód je GPL-3.0-or-later (kvůli Slintu), z upraveného stremio-web se nic nekopíruje. libmpv zůstává
samostatná přibalená knihovna.

## Pořadí

1. Zkouška: okno, mpv a průhledné ovládání nad videem.
2. Addony, TMDB, řazení zdrojů, úložiště.
3. Obrazovky: Detail a Doplňky, potom Domů, Objevit, Hledat a Knihovna.
4. HDR, titulky a instalátor.
