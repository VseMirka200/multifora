//! Migration-only real framebuffer capture, with logical region coordinates.
//! No screenshots are synthesized. A run either saves the renderer's pixels
//! or reports a missing/failed capture.
use std::{collections::BTreeMap, fs, io, path::PathBuf};

use eframe::egui;
use serde_json::json;

pub struct CaptureSpec {
    pub output: PathBuf,
    pub scenario: String,
    pub theme: String,
}

impl CaptureSpec {
    pub fn new(output: PathBuf, scenario: &str, theme: &str) -> io::Result<Self> {
        if !matches!(
            scenario,
            "rename"
                | "rename-filled"
                | "convert"
                | "compress"
                | "merge"
                | "settings-general"
                | "settings-queue"
                | "settings-windows"
                | "settings-engines"
                | "help"
        ) || !matches!(theme, "light" | "dark")
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Unknown visual scenario or theme",
            ));
        }
        fs::create_dir(&output)?;
        Ok(Self {
            output,
            scenario: scenario.into(),
            theme: theme.into(),
        })
    }
}

pub struct Capture {
    pub spec: CaptureSpec,
    regions: BTreeMap<String, [f32; 4]>,
    stable_frames: u32,
    requested: bool,
}

impl Capture {
    pub fn new(spec: CaptureSpec) -> Self {
        Self {
            spec,
            regions: BTreeMap::new(),
            stable_frames: 0,
            requested: false,
        }
    }

    pub fn mark(&mut self, name: &str, rect: egui::Rect) {
        self.regions.insert(
            name.into(),
            [rect.min.x, rect.min.y, rect.width(), rect.height()],
        );
    }

    pub fn tick(&mut self, ctx: &egui::Context, ready: bool, rows: usize) {
        let screenshot = ctx.input(|input| {
            input.events.iter().find_map(|event| {
                if let egui::Event::Screenshot { image, .. } = event {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(screenshot) = screenshot {
            let result = (|| -> io::Result<()> {
                let [width, height] = screenshot.size;
                let width = u32::try_from(width).map_err(io::Error::other)?;
                let height = u32::try_from(height).map_err(io::Error::other)?;
                if width == 0 || height == 0 {
                    return Err(io::Error::other("Empty screenshot"));
                }
                let rgba = screenshot
                    .pixels
                    .iter()
                    .flat_map(|pixel| pixel.to_array())
                    .collect::<Vec<_>>();
                let image = image::RgbaImage::from_raw(width, height, rgba)
                    .ok_or_else(|| io::Error::other("Invalid renderer pixel count"))?;
                image
                    .save(self.spec.output.join("window.png"))
                    .map_err(io::Error::other)?;
                let metadata = json!({
                    "scenario":self.spec.scenario, "theme":self.spec.theme,
                    "pixels":[width,height], "pixels_per_point":ctx.pixels_per_point(),
                    "regions":self.regions, "rows":rows
                });
                fs::write(
                    self.spec.output.join("geometry.json"),
                    serde_json::to_vec_pretty(&metadata).map_err(io::Error::other)?,
                )?;
                Ok(())
            })();
            if let Err(error) = result {
                let _ = fs::write(
                    self.spec.output.join("capture-error.txt"),
                    error.to_string(),
                );
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if ready && !self.requested {
            self.stable_frames += 1;
            if self.stable_frames >= 8 {
                self.requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
        } else if !ready {
            self.stable_frames = 0;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}
