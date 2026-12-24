<div align="center">

<img src="brand/logo.png" width="130" alt="Lumen Player logo">

# Lumen Player

**Vzdušný přehrávač filmů a seriálů pro Windows** 🎬✨
celý v Rustu, s automatickým HDR, bez účtu a bez telemetrie.

[![Release](https://img.shields.io/github/v/release/samuelthomask/lumen-player?style=for-the-badge&color=0a84ff&label=St%C3%A1hnout)](../../releases/latest)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-5e5ce6?style=for-the-badge&logo=windows11&logoColor=white)](#-instalace)
[![Rust](https://img.shields.io/badge/Rust-100%25%20native-64d2ff?style=for-the-badge&logo=rust&logoColor=white)](#-sestavení)
[![HDR](https://img.shields.io/badge/HDR-automatick%C3%A9-ff9f0a?style=for-the-badge)](#-co-umí)
[![License](https://img.shields.io/badge/Licence-GPL--3.0-30d158?style=for-the-badge)](LICENSE.txt)

🇬🇧 [English version](README.md)

</div>

> [!WARNING]
> **Tohle není návod na stahování nelegálního obsahu.** Lumen Player je jen přehrávač a žádný obsah nenabízí. Používej jen to, na co máš právo se dívat. Za doplňky a služby třetích stran odpovídáš ty.

![Lumen Player](docs/screenshots/home.png)

## 📸 Ukázky

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/detail.png" alt=""><br><sub>🎞️ <b>Detail</b>: zdroje hned vedle filmu, žádné panely navíc</sub></td>
    <td width="50%"><img src="docs/screenshots/discover.png" alt=""><br><sub>🧭 <b>Objevit</b> podle katalogu a žánru</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/player.png" alt=""><br><sub>🎬 <b>Přehrávač</b> s průhledným ovládáním, které se samo schová</sub></td>
    <td width="50%"><img src="docs/screenshots/addons.png" alt=""><br><sub>🧩 <b>Doplňky</b>: vložíš adresu a je to</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/library.png" alt=""><br><sub>📚 <b>Knihovna</b> uložená jen u tebe</sub></td>
    <td width="50%"><img src="docs/screenshots/settings.png" alt=""><br><sub>🎨 <b>Vzhled</b>: barvy, velikost, průhlednost</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/light.png" alt=""><br><sub>☀️ <b>Světlý vzhled</b></sub></td>
    <td width="50%"><img src="docs/screenshots/update.png" alt=""><br><sub>🔄 <b>Aktualizace</b> jedním kliknutím přímo v aplikaci</sub></td>
  </tr>
</table>

<sub>Filmy na obrázcích jsou smyšlené a jejich obrázky jsou nakreslené pro tuhle stránku.</sub>

## ✨ Co umí

### 🎨 Vzhled
- **Film přes celé okno.** Obraz je pozadím celé aplikace, najetím na plakát se plynule vymění.
- **Lišta dole**, nic nalevo. Vlastní zaoblené okno bez rámečku Windows.
- Tmavý, černý, šedý i **světlý vzhled**, osm barev, velikost rozhraní v procentech, animace jdou vypnout.

### 🎬 Přehrávač a HDR
- Video hraje **mpv** s hardwarovým dekódováním, výběrem titulků a zvuku.
- 🌈 **Automatické HDR**: u HDR videa na celé obrazovce se HDR ve Windows samo zapne a potom vrátí.
- Průhledné ovládání, nastavíš si průhlednost, velikost i za jak dlouho se schová.

### 🧩 Doplňky a zdroje
- Doplněk přidáš vložením jeho adresy. **Nic není předinstalované.**
- Filtr kvality a češtiny, vhodné zdroje jsou nahoře.
- Přehrává **přímé odkazy**. Torrenty sám nepřehrává.

### 🔄 Aktualizace
- Nová verze se ohlásí přímo v aplikaci. Klikneš na **Aktualizovat**, stáhne se, ověří a aplikace se sama znovu spustí.

## 💻 Požadavky

Windows 10 nebo 11 (64bitové). Nic dalšího se neinstaluje. Displej s HDR jen pokud chceš HDR.

## 🚀 Instalace

1. Stáhni **[`Lumen-Player-Setup.exe`](../../releases/latest/download/Lumen-Player-Setup.exe)**.
2. Spusť ho. Soubor není podepsaný, takže Windows může varovat: *Další informace → Přesto spustit*.
3. Spusť **Lumen Player** z plochy nebo z nabídky Start.

![Instalátor](docs/screenshots/installer.png)

Instaluje se vedle původního [Lumenu](https://github.com/samuelthomask/lumen), navzájem si nepřekážejí. Odinstaluješ ho v *Nastavení → Aplikace*.

## 🍿 Odkud vzít obsah

Po instalaci je Lumen Player prázdný. V **Doplňcích** vlož adresu doplňku, který používáš. Do hledání můžeš vložit i přímý odkaz na video. Katalog filmů a seriálů z TMDB se zapne bezplatným klíčem v **Nastavení**.

## 🔒 Soukromí

Bez účtu a bez telemetrie. Aplikace se připojuje jen k doplňkům, které přidáš, k TMDB, k serverům s obrázky a videem a na GitHub kvůli nové verzi. Knihovna a nastavení jsou v `%LOCALAPPDATA%\LumenRust`, adresy doplňků a klíče jsou tam zašifrované.

## 🛠 Sestavení

Ve Windows s Rustem 1.97 nebo novějším:

```powershell
cargo test --workspace
cargo build --release -p lumen
```

Vedle programu musí ležet `libmpv-2.dll`, odkud ji vzít říká [THIRD-PARTY-SOURCES.md](THIRD-PARTY-SOURCES.md). Instalátor dělá `installer/build.ps1`, celý postup je v [`build.yml`](.github/workflows/build.yml).

## 📄 Licence

GPL-3.0 nebo novější, viz [LICENSE.txt](LICENSE.txt). Rozhraní [Slint](https://slint.dev), video [mpv](https://mpv.io), písmo Inter (OFL). Tento produkt používá TMDB API, ale není schválen ani certifikován TMDB.

<div align="center">

Vytvořil s 💙 **Samuel Thomas Konečný** · [Instagram](https://www.instagram.com/samuelthomasko)

</div>
