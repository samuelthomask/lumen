//! Stahování a zmenšování obrázků mimo vlákno rozhraní.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::Cursor;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use slint::{Color, Image, Model, Rgba8Pixel, SharedPixelBuffer, VecModel};
use tokio::runtime::Handle;
use tokio::sync::Semaphore;

use crate::Tile;

type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// Dlaždice stačí malé; 150 jich zabere asi 80 MB.
const TILE: (u32, u32) = (480, 270);
const LARGE: (u32, u32) = (1920, 1080);
const REMEMBERED: usize = 150;
const MAX_FILE: usize = 20 * 1024 * 1024;

pub struct Images {
    runtime: Handle,
    http: reqwest::Client,
    slots: Arc<Semaphore>,
    tiles: RefCell<(HashMap<String, Pixels>, VecDeque<String>)>,
}

impl Images {
    pub fn new(runtime: Handle) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("Lumen")
            .timeout(Duration::from_secs(20))
            .build();
        Self {
            runtime,
            http: http.unwrap_or_default(),
            slots: Arc::new(Semaphore::new(8)),
            tiles: RefCell::default(),
        }
    }

    pub async fn large(&self, url: &str) -> Option<Image> {
        self.fetch(url.to_owned(), LARGE)
            .await
            .map(Image::from_rgba8)
    }

    async fn tile(&self, url: &str) -> Option<Image> {
        // Na dlaždici stačí menší verze obrázku z TMDB.
        let url = url.replace("image.tmdb.org/t/p/w1280/", "image.tmdb.org/t/p/w780/");
        if let Some(pixels) = self.tiles.borrow().0.get(&url) {
            return Some(Image::from_rgba8(pixels.clone()));
        }
        let pixels = self.fetch(url.clone(), TILE).await?;
        let (known, order) = &mut *self.tiles.borrow_mut();
        if known.insert(url.clone(), pixels.clone()).is_none() {
            order.push_back(url);
        }
        if order.len() > REMEMBERED
            && let Some(oldest) = order.pop_front()
        {
            known.remove(&oldest);
        }
        Some(Image::from_rgba8(pixels))
    }

    /// Postupně doplní obrázky do dlaždic. Zahozený seznam už dál neplní.
    pub fn fill(self: &Rc<Self>, tiles: &Rc<VecModel<Tile>>, from: usize, urls: Vec<String>) {
        for (offset, url) in urls
            .into_iter()
            .enumerate()
            .filter(|(_, url)| !url.is_empty())
        {
            let images = self.clone();
            let tiles = Rc::downgrade(tiles);
            let _ = slint::spawn_local(async move {
                let Some(image) = images.tile(&url).await else {
                    return;
                };
                let Some(tiles) = tiles.upgrade() else { return };
                if let Some(mut tile) = tiles.row_data(from + offset) {
                    tile.image = image;
                    tile.loaded = true;
                    tiles.set_row_data(from + offset, tile);
                }
            });
        }
    }

    async fn fetch(&self, url: String, size: (u32, u32)) -> Option<Pixels> {
        let (http, slots) = (self.http.clone(), self.slots.clone());
        let work = async move {
            let _slot = slots.acquire_owned().await.ok()?;
            let mut response = http.get(url).send().await.ok()?.error_for_status().ok()?;
            let mut file = Vec::new();
            while let Some(chunk) = response.chunk().await.ok()? {
                if file.len() + chunk.len() > MAX_FILE {
                    return None;
                }
                file.extend_from_slice(&chunk);
            }
            tokio::task::spawn_blocking(move || decode(&file, size))
                .await
                .ok()?
        };
        self.runtime.spawn(work).await.ok()?
    }
}

/// Převládající barva obrázku pro jemný nádech pozadí. Skoro šedý obrázek žádnou nemá.
pub fn tint(image: &Image) -> Option<Color> {
    let pixels = image.to_rgba8()?;
    let (width, height) = (pixels.width() as usize, pixels.height() as usize);
    let data = pixels.as_slice();
    let (mut sum, mut total) = ([0.0_f32; 3], 0.0);
    for index in 0..32 * 32 {
        let (x, y) = (index % 32 * width / 32, index / 32 * height / 32);
        let pixel = data.get(y * width + x)?;
        let color = Color::from_rgb_u8(pixel.r, pixel.g, pixel.b).to_hsva();
        // Syté a dost světlé body rozhodují, tmavé a šedé skoro ne.
        let weight = color.saturation * color.saturation * color.value + 0.01;
        for (sum, part) in sum.iter_mut().zip([pixel.r, pixel.g, pixel.b]) {
            *sum += f32::from(part) * weight;
        }
        total += weight;
    }
    let [r, g, b] = sum.map(|part| (part / total) as u8);
    let color = Color::from_rgb_u8(r, g, b).to_hsva();
    (color.saturation > 0.15)
        .then(|| Color::from_hsva(color.hue, color.saturation.clamp(0.55, 0.9), 0.9, 1.0))
}

fn decode(file: &[u8], (width, height): (u32, u32)) -> Option<Pixels> {
    let mut reader = image::ImageReader::new(Cursor::new(file))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(10_000);
    limits.max_image_height = Some(10_000);
    reader.limits(limits);
    let mut picture = reader.decode().ok()?;
    // Zmenšit jen na tolik, aby plocha zůstala celá pokrytá.
    let scale = (f64::from(width) / f64::from(picture.width()))
        .max(f64::from(height) / f64::from(picture.height()));
    if scale < 1.0 {
        let size = |length: u32| ((f64::from(length) * scale).round() as u32).max(1);
        picture = picture.thumbnail_exact(size(picture.width()), size(picture.height()));
    }
    let picture = picture.into_rgba8();
    Some(Pixels::clone_from_slice(
        picture.as_raw(),
        picture.width(),
        picture.height(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        image::RgbImage::new(width, height)
            .write_to(&mut file, image::ImageFormat::Png)
            .unwrap();
        file.into_inner()
    }

    #[test]
    fn finds_the_main_color() {
        let paint = |r, g, b| {
            let mut pixels = Pixels::new(64, 36);
            for pixel in pixels.make_mut_slice() {
                *pixel = Rgba8Pixel::new(r, g, b, 255);
            }
            tint(&Image::from_rgba8(pixels))
        };
        let red = paint(120, 20, 10).unwrap();
        assert!(red.red() > 200 && red.green() < 110);
        assert!(paint(90, 90, 90).is_none());
    }

    #[test]
    fn shrinks_but_still_covers_the_tile() {
        let poster = decode(&png(1000, 1500), TILE).unwrap();
        assert_eq!((poster.width(), poster.height()), (480, 720));
        let small = decode(&png(100, 50), TILE).unwrap();
        assert_eq!((small.width(), small.height()), (100, 50));
        assert!(decode(b"<svg/>", TILE).is_none());
    }
}
