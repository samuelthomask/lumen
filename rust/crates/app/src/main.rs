#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod addons;
mod browse;
mod detail;
mod images;
mod lumen;
mod playback;

slint::include_modules!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()?;
    let ui = Main::new()?;
    let lumen = lumen::Lumen::new(&ui, runtime.handle().clone())?;
    lumen.connect();
    lumen.start();
    ui.run()?;
    lumen.stop_playing();
    drop(lumen);
    // Rozběhnuté dotazy na síť nemají zdržet zavření.
    runtime.shutdown_background();
    Ok(())
}
