//! Aktualizace z aplikace: vydání na GitHubu, ověřené stažení a tichý instalátor.

use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::lumen::Lumen;

const REPOSITORY: &str = "samuelthomask/lumen-player";
const INSTALLER: &str = "Lumen-Player-Setup.exe";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Instalátor má kolem 50 MB, cokoli nad tuhle mez není on.
const LARGEST: u64 = 500 * 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// `sha256:…`, počítá ho GitHub při nahrání souboru.
    digest: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    version: String,
    url: String,
    sha256: String,
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    version
        .trim_start_matches('v')
        .split('.')
        .map(|part| part.parse().ok())
        .collect()
}

/// Vydání, které je novější než běžící verze a má ověřitelný instalátor z našeho repozitáře.
fn newer(release: Release, current: &str) -> Option<Update> {
    if numbers(&release.tag_name)? <= numbers(current)? {
        return None;
    }
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == INSTALLER)?;
    let folder = format!("https://github.com/{REPOSITORY}/releases/download/");
    #[cfg(not(debug_assertions))]
    let trusted = asset.browser_download_url.starts_with(&folder);
    // Vývojové sestavení se zkouší proti místnímu serveru.
    #[cfg(debug_assertions)]
    let trusted = asset.browser_download_url.starts_with(&folder)
        || asset.browser_download_url.starts_with("http://127.0.0.1:");
    let sha256 = asset.digest?.strip_prefix("sha256:")?.to_lowercase();
    (trusted && sha256.len() == 64).then(|| Update {
        version: release.tag_name.trim_start_matches('v').into(),
        url: asset.browser_download_url,
        sha256,
    })
}

fn http() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("LumenPlayer")
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()
        .ok()
}

/// `None` = nešlo to zjistit, `Some(None)` = verze je nejnovější.
async fn latest() -> Option<Option<Update>> {
    #[allow(unused_mut)]
    let mut url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    #[cfg(debug_assertions)]
    if let Ok(test) = std::env::var("LUMEN_UPDATE_URL") {
        url = test;
    }
    let answer = http()?.get(url).send().await.ok()?;
    // Repozitář ještě nemá žádné vydání.
    if answer.status() == reqwest::StatusCode::NOT_FOUND {
        return Some(None);
    }
    let release = answer.error_for_status().ok()?.json().await.ok()?;
    Some(newer(release, VERSION))
}

/// Stáhne instalátor do dočasné složky. Soubor s jiným otiskem smaže a nespustí.
async fn download(update: Update, progress: impl Fn(f32)) -> Option<PathBuf> {
    let mut answer = http()?
        .get(&update.url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let total = answer.content_length().unwrap_or_default();
    let path = std::env::temp_dir().join(format!("Lumen-Player-Setup-{}.exe", update.version));
    let mut file = std::fs::File::create(&path).ok()?;
    let (mut hash, mut done) = (Sha256::new(), 0_u64);
    let finished = loop {
        match answer.chunk().await {
            Ok(Some(chunk)) => {
                done += chunk.len() as u64;
                hash.update(&chunk);
                if done > LARGEST || file.write_all(&chunk).is_err() {
                    break false;
                }
                if total > 0 {
                    progress(done as f32 / total as f32);
                }
            }
            Ok(None) => break true,
            Err(_) => break false,
        }
    };
    drop(file);
    let sha256: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if finished && sha256 == update.sha256 {
        return Some(path);
    }
    let _ = std::fs::remove_file(path);
    None
}

/// Složka nainstalované aplikace. Rozbalená verze bez odinstalátoru se sama přepsat neumí.
fn installed_folder() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_owned();
    folder.join("Uninstall.exe").exists().then_some(folder)
}

#[cfg(windows)]
fn run_installer(installer: &std::path::Path, folder: &std::path::Path) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(installer)
        .raw_arg(format!("/S /UPDATE /D=\"{}\"", folder.display()))
        .spawn()
        .is_ok()
}

#[cfg(not(windows))]
fn run_installer(_: &std::path::Path, _: &std::path::Path) -> bool {
    false
}

impl Lumen {
    /// Po startu se ptá potichu; na kliknutí odpoví i tehdy, když nic nového není.
    pub fn check_update(self: &Rc<Self>, asked: bool) {
        self.app(|app| {
            app.set_version(VERSION.into());
            app.set_update_checking(asked);
        });
        self.spawn(async move |lumen| {
            let found = lumen.background(latest()).await.flatten();
            lumen.app(|app| app.set_update_checking(false));
            match found {
                Some(Some(update)) => {
                    lumen.app(|app| app.set_update_version(update.version.as_str().into()));
                    lumen.update.replace(Some(update));
                }
                Some(None) if asked => lumen.toast(
                    lumen.t("Máš nejnovější verzi.", "You have the latest version."),
                    false,
                ),
                None if asked => lumen.toast(
                    lumen.t(
                        "Aktualizace se nepodařilo zjistit. Zkus to za chvíli.",
                        "Could not check for updates. Try again later.",
                    ),
                    true,
                ),
                _ => {}
            }
        });
    }

    /// Schová nabídku do příštího spuštění.
    pub fn hide_update(&self) {
        self.app(|app| app.set_update_version(Default::default()));
    }

    pub fn install_update(self: &Rc<Self>) {
        let Some(update) = self.update.borrow().clone() else {
            return;
        };
        if self.app(|app| app.get_update_running()) {
            return;
        }
        let Some(folder) = installed_folder() else {
            let _ = webbrowser::open(&format!("https://github.com/{REPOSITORY}/releases/latest"));
            return;
        };
        self.app(|app| {
            app.set_update_progress(0.0);
            app.set_update_running(true);
        });
        self.spawn(async move |lumen| {
            let ui = lumen.ui.clone();
            let progress = move |part: f32| {
                let _ = ui.upgrade_in_event_loop(move |ui| {
                    use slint::ComponentHandle;
                    ui.global::<crate::App>().set_update_progress(part);
                });
            };
            let file = lumen.background(download(update, progress)).await.flatten();
            if file.is_some_and(|file| run_installer(&file, &folder)) {
                // Instalátor počká, až se aplikace zavře, a pak ji znovu spustí.
                let _ = slint::quit_event_loop();
                return;
            }
            lumen.app(|app| app.set_update_running(false));
            lumen.toast(
                lumen.t(
                    "Aktualizace se nepovedla. Zkus to znovu.",
                    "The update failed. Try again.",
                ),
                true,
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, url: &str, digest: Option<&str>) -> Release {
        Release {
            tag_name: tag.into(),
            assets: vec![Asset {
                name: INSTALLER.into(),
                browser_download_url: url.into(),
                digest: digest.map(str::to_owned),
            }],
        }
    }

    #[test]
    fn offers_only_newer_and_verifiable_releases() {
        let ours = format!("https://github.com/{REPOSITORY}/releases/download/v1.10.0/{INSTALLER}");
        let digest = format!("sha256:{}", "AB".repeat(32));
        let found = |tag, url: &str, digest| newer(release(tag, url, digest), "1.9.0");
        let update = found("v1.10.0", &ours, Some(&digest)).unwrap();
        assert_eq!(
            (update.version.as_str(), update.sha256),
            ("1.10.0", "ab".repeat(32))
        );
        assert_eq!(found("v1.9.0", &ours, Some(&digest)), None);
        assert_eq!(found("v1.8.5", &ours, Some(&digest)), None);
        assert_eq!(found("beta", &ours, Some(&digest)), None);
        assert_eq!(found("v1.10.0", &ours, None), None);
        assert_eq!(
            found("v1.10.0", "https://example.com/x.exe", Some(&digest)),
            None
        );
    }
}
