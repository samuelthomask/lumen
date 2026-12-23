//! Data uživatele v jednom souboru SQLite: addony, knihovna, pozice přehrávání a nastavení.

mod protect;

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, params};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("data aplikace nejdou přečíst nebo uložit")]
    Database(#[from] rusqlite::Error),
    #[error("Windows odmítl zašifrovat tajnou hodnotu")]
    Protect,
}

type Result<T> = std::result::Result<T, Error>;

/// `url` může obsahovat osobní klíč, proto nemá `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Addon {
    pub id: i64,
    pub url: String,
    /// Manifest addonu jako JSON.
    pub manifest: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Title {
    pub kind: String,
    pub id: String,
    pub name: String,
    pub poster: String,
    pub background: String,
}

/// Rozkoukaný film nebo díl; u jednoho seriálu se drží jen poslední díl.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub title: Title,
    pub video: String,
    /// Popis dílu, například „S1 E2“.
    pub label: String,
    pub position: f64,
    pub duration: f64,
}

pub struct Store {
    db: Connection,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS addons (
    id INTEGER PRIMARY KEY, url BLOB NOT NULL, manifest TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1, place INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS library (
    kind TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, poster TEXT NOT NULL, background TEXT NOT NULL,
    added INTEGER NOT NULL, PRIMARY KEY (kind, id));
CREATE TABLE IF NOT EXISTS progress (
    kind TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, poster TEXT NOT NULL, background TEXT NOT NULL,
    video TEXT NOT NULL, label TEXT NOT NULL, position REAL NOT NULL, duration REAL NOT NULL,
    changed INTEGER NOT NULL, PRIMARY KEY (kind, id));
CREATE TABLE IF NOT EXISTS settings (name TEXT PRIMARY KEY, value BLOB NOT NULL);
";

/// Od téhle části je film brán jako dokoukaný.
const WATCHED: f64 = 0.95;

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(db: Connection) -> Result<Self> {
        db.execute_batch(SCHEMA)?;
        Ok(Self { db })
    }

    pub fn addons(&self) -> Result<Vec<Addon>> {
        let mut query = self
            .db
            .prepare("SELECT id, url, manifest, enabled FROM addons ORDER BY place, id")?;
        let rows = query.query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get(2)?,
                row.get(3)?,
            ))
        })?;
        let mut addons = Vec::new();
        for row in rows {
            let (id, url, manifest, enabled) = row?;
            // Data přenesená na jiný počítač se nedají rozšifrovat, takový addon se přeskočí.
            if let Some(url) = protect::open(&url) {
                addons.push(Addon {
                    id,
                    url,
                    manifest,
                    enabled,
                });
            }
        }
        Ok(addons)
    }

    /// Přidá addon na konec, nebo u stejné adresy jen obnoví manifest.
    pub fn save_addon(&self, url: &str, manifest: &str) -> Result<()> {
        if let Some(addon) = self.addons()?.into_iter().find(|addon| addon.url == url) {
            self.db.execute(
                "UPDATE addons SET manifest = ? WHERE id = ?",
                params![manifest, addon.id],
            )?;
            return Ok(());
        }
        let url = protect::seal(url).ok_or(Error::Protect)?;
        self.db.execute(
            "INSERT INTO addons (url, manifest, place) VALUES (?, ?, (SELECT COALESCE(MAX(place), 0) + 1 FROM addons))",
            params![url, manifest],
        )?;
        Ok(())
    }

    pub fn enable_addon(&self, id: i64, enabled: bool) -> Result<()> {
        self.db.execute(
            "UPDATE addons SET enabled = ? WHERE id = ?",
            params![enabled, id],
        )?;
        Ok(())
    }

    pub fn remove_addon(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM addons WHERE id = ?", [id])?;
        Ok(())
    }

    /// Posune addon o jedno místo nahoru, nebo dolů.
    pub fn move_addon(&mut self, id: i64, up: bool) -> Result<()> {
        let change = self.db.transaction()?;
        {
            let mut ids: Vec<i64> = change
                .prepare("SELECT id FROM addons ORDER BY place, id")?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let Some(from) = ids.iter().position(|entry| *entry == id) else {
                return Ok(());
            };
            let to = if up {
                from.saturating_sub(1)
            } else {
                (from + 1).min(ids.len() - 1)
            };
            ids.swap(from, to);
            for (place, id) in ids.iter().enumerate() {
                change.execute(
                    "UPDATE addons SET place = ? WHERE id = ?",
                    params![place as i64, id],
                )?;
            }
        }
        change.commit()?;
        Ok(())
    }

    pub fn library(&self) -> Result<Vec<Title>> {
        let sql = "SELECT kind, id, name, poster, background FROM library ORDER BY added DESC, rowid DESC";
        Ok(self
            .db
            .prepare(sql)?
            .query_map([], title)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn in_library(&self, kind: &str, id: &str) -> Result<bool> {
        Ok(self
            .db
            .prepare("SELECT 1 FROM library WHERE kind = ? AND id = ?")?
            .exists([kind, id])?)
    }

    pub fn add_to_library(&self, title: &Title) -> Result<()> {
        self.db.execute(
            "INSERT OR IGNORE INTO library VALUES (?, ?, ?, ?, ?, unixepoch())",
            [
                &title.kind,
                &title.id,
                &title.name,
                &title.poster,
                &title.background,
            ],
        )?;
        Ok(())
    }

    pub fn remove_from_library(&self, kind: &str, id: &str) -> Result<()> {
        self.db
            .execute("DELETE FROM library WHERE kind = ? AND id = ?", [kind, id])?;
        Ok(())
    }

    /// Uloží, kde se skončilo. Dokoukaný titul ze seznamu rozkoukaných zmizí.
    pub fn save_progress(&self, progress: &Progress) -> Result<()> {
        let Progress {
            title,
            video,
            label,
            position,
            duration,
        } = progress;
        if *duration > 0.0 && position / duration >= WATCHED {
            return self.clear_progress(&title.kind, &title.id);
        }
        self.db.execute(
            "INSERT OR REPLACE INTO progress VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, unixepoch())",
            params![
                title.kind,
                title.id,
                title.name,
                title.poster,
                title.background,
                video,
                label,
                position,
                duration
            ],
        )?;
        Ok(())
    }

    pub fn clear_progress(&self, kind: &str, id: &str) -> Result<()> {
        self.db
            .execute("DELETE FROM progress WHERE kind = ? AND id = ?", [kind, id])?;
        Ok(())
    }

    pub fn in_progress(&self) -> Result<Vec<Progress>> {
        let sql = "SELECT kind, id, name, poster, background, video, label, position, duration
                   FROM progress ORDER BY changed DESC, rowid DESC";
        Ok(self
            .db
            .prepare(sql)?
            .query_map([], progress)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Uložená pozice přesně tohohle filmu nebo dílu.
    pub fn position(&self, kind: &str, id: &str, video: &str) -> Result<f64> {
        let sql = "SELECT position FROM progress WHERE kind = ? AND id = ? AND video = ?";
        Ok(self
            .db
            .query_row(sql, [kind, id, video], |row| row.get(0))
            .optional()?
            .unwrap_or(0.0))
    }

    pub fn setting(&self, name: &str) -> Result<Option<String>> {
        let sql = "SELECT value FROM settings WHERE name = ?";
        let value: Option<Vec<u8>> = self
            .db
            .query_row(sql, [name], |row| row.get(0))
            .optional()?;
        Ok(value.and_then(|value| protect::open(&value)))
    }

    pub fn set_setting(&self, name: &str, value: &str) -> Result<()> {
        let value = protect::seal(value).ok_or(Error::Protect)?;
        self.db.execute(
            "INSERT OR REPLACE INTO settings VALUES (?, ?)",
            params![name, value],
        )?;
        Ok(())
    }
}

fn title(row: &Row) -> rusqlite::Result<Title> {
    Ok(Title {
        kind: row.get(0)?,
        id: row.get(1)?,
        name: row.get(2)?,
        poster: row.get(3)?,
        background: row.get(4)?,
    })
}

fn progress(row: &Row) -> rusqlite::Result<Progress> {
    Ok(Progress {
        title: title(row)?,
        video: row.get(5)?,
        label: row.get(6)?,
        position: row.get(7)?,
        duration: row.get(8)?,
    })
}
