#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod desktop;

use eframe::egui;
use multifora_app::controller::{Controller, Resources};
use multifora_platform::{ipc::collect_startup_files, profile::Profile};
use std::io;

fn main() {
    if let Err(error) = launch() {
        eprintln!("{error}");
        if std::env::args_os()
            .nth(1)
            .is_some_and(|arg| arg == "--migration-smoke-test" || arg == "--migration-visual-test")
        {
            std::process::exit(1);
        }
        rfd::MessageDialog::new()
            .set_title("Мультифора — ошибка запуска")
            .set_description(error.to_string())
            .set_level(rfd::MessageLevel::Error)
            .show();
        std::process::exit(1);
    }
}

fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let visual = args
        .first()
        .is_some_and(|arg| arg == "--migration-visual-test");
    let smoke = visual
        || args
            .first()
            .is_some_and(|arg| arg == "--migration-smoke-test");
    let capture = if visual {
        if args.len() < 5 {
            return Err(io::Error::other(
                "Visual test requires profile, output, scenario, theme and optional files",
            )
            .into());
        }
        let scenario = args[3]
            .to_str()
            .ok_or_else(|| io::Error::other("Invalid scenario"))?;
        let theme = args[4]
            .to_str()
            .ok_or_else(|| io::Error::other("Invalid theme"))?;
        Some(desktop::visual::CaptureSpec::new(
            std::path::PathBuf::from(&args[2]),
            scenario,
            theme,
        )?)
    } else {
        None
    };
    let smoke_root = if smoke {
        if !visual && args.len() != 2 {
            return Err(io::Error::other("Smoke test needs a fresh profile directory").into());
        }
        let root = std::path::PathBuf::from(&args[1]);
        std::fs::create_dir(&root)?;
        Some(root)
    } else {
        None
    };
    let profile = match &smoke_root {
        Some(root) => Profile::from_home(root),
        None => Profile::discover()?,
    };
    let executable = std::env::current_exe()?;
    let startup = if visual {
        args[5..].iter().map(std::path::PathBuf::from).collect()
    } else if smoke {
        Vec::new()
    } else {
        collect_startup_files(&args, std::slice::from_ref(&executable))
    };
    #[cfg(windows)]
    let _instance = if smoke {
        None
    } else {
        use multifora_platform::ipc::{
            enqueue_files, ensure_token, send_files_to_running_instance, Instance,
        };
        let instance = Instance::acquire()?;
        if !instance.is_first() {
            if !startup.is_empty()
                && !send_files_to_running_instance(
                    &profile,
                    &startup,
                    10,
                    std::time::Duration::from_millis(100),
                )
                .unwrap_or(false)
            {
                enqueue_files(&profile, &startup)?;
            }
            return Ok(());
        }
        ensure_token(&profile)?;
        let _ = multifora_platform::shell::set_app_user_model_id();
        Some(instance)
    };
    let mut resources = Resources::discover(&profile)?;
    if let Some(root) = &smoke_root {
        resources.engine_cache = root.join("engine-cache");
    }
    let mut controller = Controller::open(profile, resources)?;
    if let Some(spec) = &capture {
        controller.settings.theme_mode = spec.theme.clone();
        controller.settings.window_size = Some([1128, 804]);
        controller.settings.window_pos = None;
        controller.settings.window_maximized = false;
        controller.settings.auto_update_engines = false;
        controller.settings.auto_check_updates = false;
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Мультифора")
        .with_min_inner_size([900.0, 550.0])
        .with_inner_size(
            controller
                .settings
                .window_size
                .map_or([1128.0, 804.0], |size| [size[0] as f32, size[1] as f32]),
        )
        .with_maximized(controller.settings.window_maximized)
        .with_drag_and_drop(true);
    if let Some(pos) = controller.settings.window_pos {
        viewport = viewport.with_position([pos[0] as f32, pos[1] as f32]);
    }
    if let Ok(icon) = image::load_from_memory_with_format(
        include_bytes!("../../../assets/icon.ico"),
        image::ImageFormat::Ico,
    ) {
        let icon = icon.to_rgba8();
        let (width, height) = icon.dimensions();
        viewport = viewport.with_icon(egui::IconData {
            rgba: icon.into_raw(),
            width,
            height,
        });
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Мультифора",
        options,
        Box::new(move |cc| {
            if smoke {
                if let Some(gl) = &cc.gl {
                    use eframe::glow::HasContext;
                    // При создании приложения eframe уже сделал контекст текущим.
                    let (renderer, version) = unsafe {
                        (
                            gl.get_parameter_string(eframe::glow::RENDERER),
                            gl.get_parameter_string(eframe::glow::VERSION),
                        )
                    };
                    eprintln!("OpenGL renderer: {renderer}; version: {version}");
                }
            }
            let mut app = desktop::Desktop::new(cc, controller, startup, smoke);
            if let Some(spec) = capture {
                app.configure_capture(spec);
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| io::Error::other(error.to_string()))?;
    if let Some(root) = smoke_root {
        std::fs::write(
            root.join("window-closed.ok"),
            b"Multifora GUI started and closed successfully\n",
        )?;
    }
    Ok(())
}
