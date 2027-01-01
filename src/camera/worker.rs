//! Le fil qui parle à l'appareil : une commande à la fois, sans bloquer la fenêtre.

use crate::lang::tr;

use super::fuji;
use super::Transport;
use crate::auto;
use crate::edit::{self, Edit};
use crate::layer::Layer;
use crate::output::Output;
use crate::raf;
use crate::recipe::Recipe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

pub struct Job {
    pub source: PathBuf,
    pub recipe: Recipe,
    pub edit: Edit,
    /// Les zones retouchées, à l'enregistrement.
    pub layers: Vec<Layer>,
}

pub enum Request {
    ReadSlots,
    Preview { job: Job },
    Export { jobs: Vec<Job>, folder: PathBuf, output: Output },
    /// Chercher de meilleurs tons pour ces RAW, à partir de leurs réglages.
    Auto { jobs: Vec<Job> },
    /// Écrire une recette dans C1–C7, après avoir sauvegardé l'ancienne.
    WriteSlot { slot: u16, recipe: Recipe },
    RestoreSlot { slot: u16 },
    ReorderSlots { order: Vec<u16> },
}

pub enum Event {
    /// Vrai : mode conversion RAW ; faux : mode lecteur de carte.
    Mode(bool),
    Slots(Result<Vec<(u16, Recipe)>, String>),
    Preview { source: PathBuf, recipe: Recipe, result: Result<Vec<u8>, String> },
    Progress { done: usize, total: usize, current: String },
    ExportDone { written: Vec<PathBuf>, failed: Vec<String>, cancelled: bool },
    /// Fin du réglage automatique, rendu en une fois pour s'annuler d'un coup.
    AutoDone { adjusted: Vec<Adjusted>, unchanged: usize, failed: Vec<String>, cancelled: bool },
    /// Fin d'une écriture ou d'un rétablissement : le message à afficher.
    SlotWritten(Result<String, String>),
}

/// Une photo corrigée : ses réglages et leur aperçu.
pub struct Adjusted {
    pub source: PathBuf,
    pub recipe: Recipe,
    pub jpeg: Vec<u8>,
}

/// Essais au plus par photo.
const AUTO_TRIES: usize = 3;

struct Uploaded {
    path: PathBuf,
    generation: u64,
    profile: Vec<u8>,
    shot_dr: Option<i32>,
}

fn prepare<'a>(
    t: &dyn Transport,
    cache: &'a mut Option<Uploaded>,
    path: &Path,
    generation: u64,
) -> Result<&'a Uploaded, String> {
    let fresh = cache.as_ref().is_some_and(|u| u.path == path && u.generation == generation);
    if !fresh {
        *cache = None;
        let raf = std::fs::read(path).map_err(|e| tf!("can't read the file: {e}", "lecture impossible : {e}"))?;
        fuji::upload(t, &raf)?;
        let profile = fuji::shot_profile(t)?;
        *cache = Some(Uploaded { path: path.to_path_buf(), generation, profile, shot_dr: raf::shot_dr(path) });
    }
    Ok(cache.as_ref().unwrap_or_else(|| panic!("{}", tr("RAF sent", "RAF envoyé"))))
}

fn develop(
    t: &dyn Transport,
    cache: &mut Option<Uploaded>,
    job: &Job,
    generation: u64,
    full: bool,
) -> Result<Vec<u8>, String> {
    let up = prepare(t, cache, &job.source, generation)?;
    let mut profile = up.profile.clone();
    fuji::patch_profile(&mut profile, &job.recipe, up.shot_dr)?;
    let result = fuji::convert(t, &profile, full);
    if result.is_err() {
        // L'état de l'appareil est incertain : renvoyer le RAF la prochaine fois.
        *cache = None;
    }
    result
}

/// Essaie quelques corrections en regardant à chaque fois le rendu de
/// l'appareil, et garde la meilleure. `None` : rien de mieux que l'existant.
fn adjust(t: &dyn Transport, cache: &mut Option<Uploaded>, job: &Job, generation: u64) -> Result<Option<Adjusted>, String> {
    let original = raf::jpeg_bytes(&job.source)?;
    let shot = raf::info(&original).shot;
    // Sans recette, l'image de prise de vue est le rendu de départ.
    let mut jpeg = match job.recipe.is_empty() {
        true => original,
        false => develop(t, cache, job, generation, false)?,
    };
    let start = auto::Values {
        exposure: (job.recipe.exposure.unwrap_or(0) as f32 * 0.003).round() as i32,
        highlight: job.recipe.highlight.or(shot.highlight).unwrap_or(0),
        shadow: job.recipe.shadow.or(shot.shadow).unwrap_or(0),
    };
    let mut tones = auto::measure(&jpeg, &job.edit)?;
    let mut now = start;
    let mut lowest = auto::penalty(&tones);
    let mut best = None;
    for _ in 0..AUTO_TRIES {
        if lowest < 0.5 {
            break;
        }
        let next = auto::propose(&tones, now, start);
        if next == now {
            break;
        }
        now = next;
        let mut recipe = job.recipe.clone();
        if now.exposure != start.exposure {
            recipe.exposure = Some((now.exposure as f32 * 1000.0 / 3.0).round() as i32);
        }
        if now.highlight != start.highlight {
            recipe.highlight = Some(now.highlight);
        }
        if now.shadow != start.shadow {
            recipe.shadow = Some(now.shadow);
        }
        let trial = Job { source: job.source.clone(), recipe: recipe.clone(), edit: job.edit, layers: Vec::new() };
        jpeg = develop(t, cache, &trial, generation, false)?;
        tones = auto::measure(&jpeg, &job.edit)?;
        let penalty = auto::penalty(&tones);
        if penalty < lowest - 0.2 {
            lowest = penalty;
            best = Some(Adjusted { source: job.source.clone(), recipe, jpeg: jpeg.clone() });
        }
    }
    Ok(best)
}

pub fn run(
    t: impl Transport,
    requests: Receiver<Request>,
    events: Sender<Event>,
    generation: impl Fn() -> u64,
    cancel: Arc<AtomicBool>,
    wake: impl Fn(),
) {
    let mut cache: Option<Uploaded> = None;
    let mut pending = Vec::new();
    loop {
        if pending.is_empty() {
            match requests.recv() {
                Ok(r) => pending.push(r),
                Err(_) => return,
            }
        }
        pending.extend(requests.try_iter());
        // Seul le dernier aperçu demandé compte.
        let last_preview = pending.iter().rposition(|r| matches!(r, Request::Preview { .. }));
        if let Some(last) = last_preview {
            let mut i = 0;
            pending.retain(|r| {
                let keep = !matches!(r, Request::Preview { .. }) || i == last;
                i += 1;
                keep
            });
        }
        match pending.remove(0) {
            Request::ReadSlots => {
                match fuji::can_convert(&t) {
                    Ok(true) => {
                        let _ = events.send(Event::Mode(true));
                        let _ = events.send(Event::Slots(fuji::read_slots(&t)));
                    }
                    Ok(false) => {
                        let _ = events.send(Event::Mode(false));
                    }
                    Err(e) => {
                        let _ = events.send(Event::Slots(Err(e)));
                    }
                }
            }
            Request::Preview { job } => {
                let result = develop(&t, &mut cache, &job, generation(), false);
                let _ = events.send(Event::Preview { source: job.source, recipe: job.recipe, result });
            }
            Request::Export { jobs, folder, output } => {
                let total = jobs.len();
                let mut written = Vec::new();
                let mut failed = Vec::new();
                let mut cancelled = false;
                for (done, job) in jobs.into_iter().enumerate() {
                    if cancel.load(Ordering::Relaxed) {
                        cancelled = true;
                        break;
                    }
                    let name = job.source.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let _ = events.send(Event::Progress { done, total, current: name.clone() });
                    wake();
                    // Un JPEG n'a rien à demander à l'appareil.
                    let image = if raf::is_raf(&job.source) {
                        develop(&t, &mut cache, &job, generation(), true)
                    } else {
                        raf::jpeg_bytes(&job.source)
                    };
                    let image = image.and_then(|image| match job.layers.is_empty() {
                        true => Ok(image),
                        false => crate::detect::render(&image, &raf::jpeg_bytes(&job.source)?, &job.layers),
                    });
                    let outcome = image
                        .and_then(|image| edit::write_export(&image, &job.source, &folder, &job.edit, &output));
                    match outcome {
                        Ok(p) => written.push(p),
                        Err(e) => failed.push(format!("{name} : {e}")),
                    }
                }
                let _ = events.send(Event::ExportDone { written, failed, cancelled });
            }
            Request::Auto { jobs } => {
                let total = jobs.len();
                let mut adjusted = Vec::new();
                let mut failed = Vec::new();
                let (mut unchanged, mut cancelled) = (0, false);
                for (done, job) in jobs.into_iter().enumerate() {
                    if cancel.load(Ordering::Relaxed) {
                        cancelled = true;
                        break;
                    }
                    let name = job.source.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let _ = events.send(Event::Progress { done, total, current: name.clone() });
                    wake();
                    match adjust(&t, &mut cache, &job, generation()) {
                        Ok(Some(a)) => adjusted.push(a),
                        Ok(None) => unchanged += 1,
                        Err(e) => failed.push(format!("{name} : {e}")),
                    }
                }
                let _ = events.send(Event::AutoDone { adjusted, unchanged, failed, cancelled });
            }
            Request::WriteSlot { slot, recipe } => {
                let result = fuji::write_slot(&t, slot, &recipe, super::backups::save)
                    .map(|missing| match missing.is_empty() {
                        true => tf!("“{}” written to C{slot}", "« {} » écrite dans C{slot}", recipe.name),
                        false => tf!("“{}” written to C{slot}, without: {} (not on this camera)", "« {} » écrite dans C{slot}, sans : {} (absent de cet appareil)", recipe.name, missing.join(", ")),
                    });
                let _ = events.send(Event::SlotWritten(result));
                let _ = events.send(Event::Slots(fuji::read_slots(&t)));
            }
            Request::ReorderSlots { order } => {
                let result = fuji::reorder_slots(&t, &order, super::backups::save)
                    .map(|_| tr("Camera recipes reordered", "Recettes de l'appareil reclassées").to_string());
                let _ = events.send(Event::SlotWritten(result));
                let _ = events.send(Event::Slots(fuji::read_slots(&t)));
            }
            Request::RestoreSlot { slot } => {
                let result = super::backups::latest(slot)
                    .ok_or_else(|| tf!("no backup of C{slot}", "aucune sauvegarde de C{slot}"))
                    .and_then(|b| fuji::restore_slot(&t, &b))
                    .map(|_| tf!("Previous C{slot} setting restored", "Ancien réglage de C{slot} rétabli"));
                let _ = events.send(Event::SlotWritten(result));
                let _ = events.send(Event::Slots(fuji::read_slots(&t)));
            }
        }
        wake();
    }
}
