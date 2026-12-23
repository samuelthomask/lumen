//! Stránka Doplňky a seznam nainstalovaných addonů.

use std::rc::Rc;

use lumen_addons::{AddonUrl, Error, Manifest};
use slint::{ModelRc, VecModel};

use crate::AddonRow;
use crate::Page;
use crate::lumen::Lumen;

#[derive(Clone)]
pub struct Installed {
    pub id: i64,
    pub url: AddonUrl,
    pub manifest: Manifest,
    pub enabled: bool,
}

impl Lumen {
    pub fn load_addons(self: &Rc<Self>) {
        let stored = self.saved(self.store.borrow().addons()).unwrap_or_default();
        let addons: Vec<_> = stored
            .into_iter()
            .filter_map(|addon| {
                Some(Installed {
                    id: addon.id,
                    url: AddonUrl::parse(&addon.url)?,
                    manifest: serde_json::from_str(&addon.manifest).ok()?,
                    enabled: addon.enabled,
                })
            })
            .collect();
        let rows: Vec<_> = addons
            .iter()
            .map(|addon| AddonRow {
                id: addon.id as i32,
                name: addon.manifest.name.as_str().into(),
                version: addon.manifest.version.as_str().into(),
                description: addon.manifest.description.replace('\n', " ").into(),
                enabled: addon.enabled,
                configurable: addon.manifest.behavior_hints.configurable,
            })
            .collect();
        *self.addons.borrow_mut() = addons;
        self.app(|app| app.set_addons(ModelRc::new(VecModel::from(rows))));
    }

    /// Zapnuté addony, které mají k tomuto titulu co říct.
    pub fn addons_for(&self, resource: &str, kind: &str, id: &str) -> Vec<Installed> {
        let addons = self.addons.borrow();
        addons
            .iter()
            .filter(|addon| addon.enabled && addon.manifest.supports(resource, kind, id))
            .cloned()
            .collect()
    }

    fn addons_changed(self: &Rc<Self>) {
        self.load_addons();
        self.reload_catalogs();
    }

    pub fn add_addons(self: &Rc<Self>, text: &str) {
        let (urls, invalid) = AddonUrl::parse_many(text);
        if urls.is_empty() {
            self.toast(
                self.t(
                    "Vlož adresu, která začíná https://",
                    "Paste an address that starts with https://",
                ),
                true,
            );
            return;
        }
        self.app(|app| app.set_adding(true));
        self.spawn(async move |lumen| {
            let mut added = Vec::new();
            let mut needs_setup = false;
            // Adresy se v hlášce nikdy neukazují, může v nich být klíč. Stačí důvod.
            let mut problems: Vec<String> = Vec::new();
            let count = urls.len();
            for (index, url) in urls.into_iter().enumerate() {
                let (client, address) = (lumen.client.clone(), url.clone());
                let result = lumen
                    .background(async move { client.manifest(&address).await })
                    .await;
                match result.unwrap_or(Err(Error::Offline)) {
                    Ok(manifest) => {
                        let json = serde_json::to_string(&manifest).unwrap_or_default();
                        if lumen
                            .saved(lumen.store.borrow().save_addon(&url.secret(), &json))
                            .is_some()
                        {
                            needs_setup |= manifest.behavior_hints.configuration_required;
                            added.push(manifest.name);
                        }
                    }
                    Err(error) if count == 1 => problems.push(lumen.addon_error(error)),
                    Err(error) => {
                        problems.push(format!("{}. {}", index + 1, lumen.addon_error(error)))
                    }
                }
            }
            lumen.app(|app| app.set_adding(false));
            if !added.is_empty() {
                lumen.addons_changed();
            }
            if !invalid.is_empty() {
                problems.push(format!(
                    "{}: {}",
                    lumen.t("neplatné adresy", "invalid addresses"),
                    invalid.len()
                ));
            }
            let mut message = String::new();
            if !added.is_empty() {
                message = format!("{}: {}. ", lumen.t("Přidáno", "Added"), added.join(", "));
            }
            if needs_setup {
                message += lumen.t(
                    "Doplněk je ještě potřeba nastavit. ",
                    "The addon still needs to be configured. ",
                );
            }
            if !problems.is_empty() {
                message += &format!(
                    "{}: {}",
                    lumen.t("Nepodařilo se", "Failed"),
                    problems.join("; ")
                );
            }
            lumen.toast(message.trim(), !problems.is_empty());
        });
    }

    pub fn addon_error(&self, error: Error) -> String {
        match error {
            Error::Timeout => self.t("neodpověděl včas", "did not answer in time").into(),
            Error::Offline => self.t("nejde se připojit", "cannot connect").into(),
            Error::Status(code) => format!(
                "{} {code}",
                self.t("server vrátil chybu", "server returned error")
            ),
            Error::Invalid => self.t("odpověď nejde přečíst", "unreadable answer").into(),
        }
    }

    pub fn enable_addon(self: &Rc<Self>, id: i32, enabled: bool) {
        self.saved(self.store.borrow().enable_addon(id.into(), enabled));
        self.addons_changed();
    }

    pub fn move_addon(self: &Rc<Self>, id: i32, up: bool) {
        self.saved(self.store.borrow_mut().move_addon(id.into(), up));
        self.addons_changed();
    }

    pub fn remove_addon(self: &Rc<Self>, id: i32) {
        self.saved(self.store.borrow().remove_addon(id.into()));
        self.addons_changed();
    }

    pub fn configure_addon(self: &Rc<Self>, id: i32) {
        let page = self
            .addons
            .borrow()
            .iter()
            .find(|addon| addon.id == i64::from(id))
            .map(|addon| addon.url.configure());
        if let Some(page) = page {
            self.open_browser(&page);
        }
    }

    pub fn open_browser(self: &Rc<Self>, url: &str) {
        if webbrowser::open(url).is_err() {
            self.toast(
                self.t(
                    "Prohlížeč se nepodařilo otevřít.",
                    "The browser could not be opened.",
                ),
                true,
            );
        }
    }

    /// Adresa addonu vložená do vyhledávání.
    pub fn add_from_search(self: &Rc<Self>, text: &str) {
        self.go(Page::Addons);
        self.add_addons(text);
    }
}
