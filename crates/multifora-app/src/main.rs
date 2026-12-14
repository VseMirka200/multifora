#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod desktop;

use std::io;
use eframe::egui;
use multifora_app::controller::{Controller, Resources};
use multifora_platform::{ipc::collect_startup_files, profile::Profile};

fn main() {
    if let Err(error) = launch() {
        eprintln!("{error}");
        rfd::MessageDialog::new()
            .set_title("Мультифора — ошибка запуска")
            .set_description(error.to_string())
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let profile = Profile::discover()?;
    let executable = std::env::current_exe()?;
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let startup = collect_startup_files(&args, std::slice::from_ref(&executable));
    #[cfg(windows)]
    let _instance = {
        use multifora_platform::ipc::{enqueue_files, ensure_token, send_files_to_running_instance, Instance};
        let instance = Instance::acquire()?;
        if !instance.is_first() {
            if !startup.is_empty() && !send_files_to_running_instance(&profile, &startup, 10, std::time::Duration::from_millis(100)).unwrap_or(false) {
                enqueue_files(&profile, &startup)?;
            }
            return Ok(());
        }
        ensure_token(&profile)?;
        let _ = multifora_platform::shell::set_app_user_model_id();
        instance
    };
    let resources = Resources::discover(&profile)?;
    let controller = Controller::open(profile, resources)?;
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Мультифора")
        .with_min_inner_size([900.0, 550.0])
        .with_inner_size(controller.settings.window_size.map_or([1128.0, 804.0], |size| [size[0] as f32, size[1] as f32]))
        .with_maximized(controller.settings.window_maximized)
        .with_drag_and_drop(true);
    if let Some(pos) = controller.settings.window_pos {
        viewport = viewport.with_position([pos[0] as f32, pos[1] as f32]);
    }
    if let Ok(icon) = image::load_from_memory_with_format(
        include_bytes!("../../../assets/icon.ico"), image::ImageFormat::Ico
    ) {
        let icon = icon.to_rgba8();
        let (width, height) = icon.dimensions();
        viewport = viewport.with_icon(egui::IconData { rgba: icon.into_raw(), width, height });
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("Мультифора", options, Box::new(move |cc| {
        let app = desktop::Desktop::new(cc, controller, startup);
        Ok(Box::new(app))
    })).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(())
}
