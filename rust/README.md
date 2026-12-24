# Lumen v Rustu (Windows)

Nativní verze Lumenu: bez webového rozhraní, bez jádra a serveru Stremia, bez Node.js. Rozhraní je Slint, video hraje mpv.
Neobsahuje žádný obsah ani addony; addon se přidá vložením jeho adresy na stránce Doplňky.

## Sestavení

Ve Windows s Rustem 1.97 nebo novějším:

```powershell
cargo test --workspace
cargo build --release -p lumen
```

Vedle `lumen.exe` musí ležet `libmpv-2.dll` (odkud ji vzít, říká `installer/THIRD-PARTY-SOURCES.md`).
Hotové sestavení dělá GitHub Actions, úloha **Rust Windows**, artefakty `Lumen-Instalator` a `Lumen-Windows` (bez instalace).
Instalátor popisuje `installer/lumen.iss` (Inno Setup 6).

Klíč TMDB se zadává v Nastavení, nebo při sestavení proměnnou `LUMEN_TMDB_KEY`.
Data jsou v `%LOCALAPPDATA%\LumenRust`; jinou složku určí proměnná `LUMEN_DATA`.

## Části

- `crates/addons` – dotazy na servery addonů
- `crates/catalog` – katalog TMDB
- `crates/prefs` – kvalita, čeština, řazení zdrojů
- `crates/store` – uložená data
- `crates/player` – mpv, okno pro video, HDR
- `crates/app` – rozhraní a propojení

Licence: GPL-3.0 nebo novější (`LICENSE.txt`).
