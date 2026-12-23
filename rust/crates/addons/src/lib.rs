//! Klient protokolu addonů: aplikace se ptá serveru addonu a dostane katalogy, popisy, zdroje a titulky.

mod address;
mod client;
mod types;

pub use address::AddonUrl;
pub use client::{Client, Error};
pub use types::{Catalog, Extra, Manifest, Meta, Resource, Source, Stream, Subtitle, Video};
