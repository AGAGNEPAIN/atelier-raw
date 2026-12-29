//! X Raw Lab : développement de RAW Fujifilm par l'appareil branché,
//! avec recettes, traitement par lot et recadrage.

#[macro_use]
mod lang;
mod analysis;
mod approx;
mod app;
mod auto;
mod camera;
mod detect;
mod edit;
mod effects;
mod folder;
mod history;
mod layer;
mod layers;
#[cfg(target_os = "macos")]
mod menu;
mod output;
mod previews;
mod raf;
mod recipe;
mod saved;
mod shelf;
mod shot;
mod thumbs;
mod ui;
mod update;

use std::path::PathBuf;

#[derive(Default, Clone)]
pub struct Options {
    pub screenshot: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    /// Pour les captures : ouvrir directement le recadrage.
    pub crop: bool,
    /// Pour les captures : ouvrir la comparaison côte à côte.
    pub compare: bool,
    /// Pour les captures : lire la carte de l'appareil branché.
    pub camera: bool,
    /// Pour les captures : ouvrir le choix du format des JPEG.
    pub export: bool,
    /// Pour les captures : poser des calques, `oval`, `linear` et `subject`.
    pub layer: Option<String>,
}

fn main() -> eframe::Result {
    let mut options = Options::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--screenshot") => options.screenshot = args.next().map(PathBuf::from),
            Some("--folder") => options.folder = args.next().map(PathBuf::from),
            Some("--crop") => options.crop = true,
            Some("--compare") => options.compare = true,
            Some("--camera") => options.camera = true,
            Some("--export") => options.export = true,
            Some("--layer") => options.layer = args.next().and_then(|n| n.into_string().ok()),
            #[cfg(target_os = "macos")]
            Some("--diagnostic-slot") => {
                if let Some(slot) = args.next().and_then(|n| n.to_str()?.parse().ok()) {
                    diagnostic_slot(slot);
                }
                return Ok(());
            }
            #[cfg(target_os = "macos")]
            Some("--diagnostic") => {
                diagnostic(args.next().map(PathBuf::from));
                return Ok(());
            }
            _ => {}
        }
    }

    let quiet = options.screenshot.is_some();
    if !quiet {
        recipe::adopt_old_data();
    }
    let mut native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("X Raw Lab")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1000.0, 640.0])
            .with_active(!quiet)
            // Sans icône ici : celle de l'application macOS est gardée.
            .with_icon(std::sync::Arc::new(egui::IconData::default())),
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    if quiet {
        use winit::platform::macos::EventLoopBuilderExtMacOS;
        native.event_loop_builder = Some(Box::new(|builder| {
            builder.with_activate_ignoring_other_apps(false);
        }));
    }
    #[cfg(target_os = "windows")]
    if quiet {
        native.viewport = native.viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
    }

    eframe::run_native("X Raw Lab", native, Box::new(move |cc| Ok(Box::new(app::App::new(cc, options)))))
}

/// Vérifie la connexion avec l'appareil, sans fenêtre : liste les recettes et,
/// si un RAF est donné, développe un aperçu à côté de lui.
#[cfg(target_os = "macos")]
fn diagnostic(raf: Option<PathBuf>) {
    use camera::{fuji, icc, Transport};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let status = icc::start_browsing();
    let start = Instant::now();
    while !status.lock().unwrap().ready {
        if start.elapsed() > Duration::from_secs(12) {
            let s = status.lock().unwrap().clone();
            println!("No camera ready (seen: {:?}, error: {:?})", s.name, s.error);
            return;
        }
        icc::pump(Duration::from_millis(100));
    }
    println!("Camera: {}", status.lock().unwrap().name.clone().unwrap_or_default());

    let shared = status.clone();
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        let t = icc::IccTransport;
        match t.command(0x1001, &[], None) {
            Ok(r) => println!("Camera info: response 0x{:04X}, {} bytes", r.code, r.data.len()),
            Err(e) => println!("Camera info: {e}"),
        }
        if let Ok(false) = fuji::can_convert(&t) {
            card_check(&shared);
            let _ = done.send(());
            return;
        }
        match fuji::read_slots(&t) {
            Ok(slots) => {
                for (n, r) in slots {
                    println!("C{n} “{}”: {}", r.name, serde_json::to_string(&r).unwrap_or_default());
                }
            }
            Err(e) => println!("Recipes: {e}"),
        }
        if let Some(path) = raf {
            let run = || -> Result<PathBuf, String> {
                let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                fuji::upload(&t, &bytes)?;
                let profile = fuji::shot_profile(&t)?;
                println!("Profile: {} bytes, {} settings", profile.len(), profile.first().copied().unwrap_or(0));
                let params: Vec<i32> = profile[0x201.min(profile.len())..]
                    .as_chunks::<4>().0.iter()
                    .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect();
                println!("As-shot settings: {params:?}");
                let jpeg = fuji::convert(&t, &profile, false)?;
                if let Ok(img) = image::load_from_memory(&jpeg) {
                    println!("Preview: {} × {} pixels, {} bytes", img.width(), img.height(), jpeg.len());
                }
                let out = std::env::temp_dir().join("xrawlab-diagnostic.jpg");
                std::fs::write(&out, jpeg).map_err(|e| e.to_string())?;
                Ok(out)
            };
            match run() {
                Ok(p) => println!("Developed preview: {}", p.display()),
                Err(e) => println!("Development: {e}"),
            }
        }
        let _ = done.send(());
    });
    while finished.try_recv().is_err() {
        icc::pump(Duration::from_millis(50));
    }
}

/// Essai réel d'écriture d'un emplacement, qui le laisse comme il était :
/// sauvegarde, réécriture de sa propre recette, comparaison, rétablissement.
#[cfg(target_os = "macos")]
fn diagnostic_slot(slot: u16) {
    use camera::{backups, fuji, icc};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let status = icc::start_browsing();
    let start = Instant::now();
    while !status.lock().unwrap().ready {
        if start.elapsed() > Duration::from_secs(12) {
            println!("No camera ready");
            return;
        }
        icc::pump(Duration::from_millis(100));
    }
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        let t = icc::IccTransport;
        let run = || -> Result<(), String> {
            if !fuji::can_convert(&t)? {
                return Err("the camera is not in RAW conversion mode".into());
            }
            let slots = fuji::read_slots(&t)?;
            let recipe = slots.into_iter().find(|s| s.0 == slot).ok_or("slot not found")?.1;
            let before = fuji::read_slot(&t, slot)?;
            backups::save(&before)?;
            println!("C{slot} “{}” backed up ({} settings)", recipe.name, before.values.len());
            let compare = |label: &str| -> Result<(), String> {
                let now = fuji::read_slot(&t, slot)?;
                let mut differences = Vec::new();
                if now.name != before.name {
                    differences.push("name".to_string());
                }
                for (prop, value) in &before.values {
                    let new = now.values.iter().find(|v| v.0 == *prop).map(|v| &v.1);
                    if new != Some(value) {
                        differences.push(format!("0x{prop:04X} {value:?} -> {new:?}"));
                    }
                }
                println!("{label} : {}", if differences.is_empty() { "identical".into() } else { differences.join(", ") });
                Ok(())
            };
            match fuji::write_slot(&t, slot, &recipe, backups::save) {
                Ok(_) => println!("Write: accepted"),
                Err(e) => println!("Write: {e}"),
            }
            compare("After writing")?;
            match fuji::restore_slot(&t, &before) {
                Ok(()) => println!("Restore: accepted"),
                Err(e) => println!("Restore: {e}"),
            }
            compare("After restore")
        };
        if let Err(e) = run() {
            println!("{e}");
        }
        let _ = done.send(());
    });
    while finished.try_recv().is_err() {
        icc::pump(Duration::from_millis(50));
    }
}

/// Mode lecteur de carte : copie le RAF le plus récent dans un dossier
/// temporaire, le vérifie, puis efface la copie.
#[cfg(target_os = "macos")]
fn card_check(status: &camera::icc::Shared) {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    while status.lock().unwrap().listing < 100 && start.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(200));
    }
    let files = status.lock().unwrap().files.clone();
    let raws: Vec<_> = files.iter().filter(|f| raf::is_raf(std::path::Path::new(&f.name))).collect();
    println!("Card: {} photos, {} RAW", files.len(), raws.len());
    let Some(file) = raws.iter().max_by(|a, b| a.date.total_cmp(&b.date)) else { return };
    let folder = std::env::temp_dir().join(format!("xrawlab-carte-{}", std::process::id()));
    let t0 = Instant::now();
    match camera::card::import(&camera::icc::IccCard, file, &folder, &mut |_| true) {
        Ok(path) => {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let jpeg = raf::jpeg_bytes(&path).and_then(|b| raf::decode_upright(&b));
            println!(
                "Copy of {}: {size}/{} bytes in {:.1} s, image {:?}",
                file.name,
                file.size,
                t0.elapsed().as_secs_f32(),
                jpeg.map(|i| (i.width(), i.height()))
            );
            let again = camera::card::import(&camera::icc::IccCard, file, &folder, &mut |_| true);
            println!("Second copy skipped: {}", again.as_ref() == Ok(&path));
        }
        Err(e) => println!("Copy: {e}"),
    }
    let _ = std::fs::remove_dir_all(folder);
}
