#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod addons;
mod browse;
mod detail;
mod images;
mod look;
mod lumen;
mod playback;
mod update;
mod zoom;

slint::include_modules!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // OpenGL průhlednost okna na skutečných kartách nezaručuje a místo videa je černá.
    // Direct3D 12 ji má přes kompozici přímo od Windows.
    #[cfg(windows)]
    {
        // Bez grafické karty ať aplikace běží aspoň pomalu. Jiné vlákno ještě neexistuje.
        unsafe { std::env::set_var("SLINT_WGPU_CPU", "1") };
        use slint::wgpu_30::{WGPUConfiguration, WGPUSettings, wgpu::Backends};
        let mut settings = WGPUSettings::default();
        settings.backends = Backends::DX12;
        slint::BackendSelector::new()
            .renderer_name("femtovg-wgpu".into())
            .require_wgpu_30(WGPUConfiguration::Automatic(settings))
            .select()?;
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()?;
    let ui = Main::new()?;
    zoom::follow_window(&ui);
    let lumen = lumen::Lumen::new(&ui, runtime.handle().clone())?;
    lumen.connect();
    lumen.start();
    // `LumenPlayer.exe video.mkv` rovnou přehrává.
    if let Some(video) = std::env::args().nth(1) {
        lumen.spawn(async move |lumen| lumen.play_link(&video));
    }
    ui.run()?;
    lumen.stop_playing();
    drop(lumen);
    // Rozběhnuté dotazy na síť nemají zdržet zavření.
    runtime.shutdown_background();
    Ok(())
}
