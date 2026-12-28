//! Les demandes de l'interface Android.

use crate::approx;
use crate::camera::card::{self, CardFile};
use crate::camera::{Transport, backups, fuji};
use crate::edit::{self, Edit};
use crate::lang::{self, tr};
use crate::output::Output;
use crate::ptp::{self, Pipe, Ptp, PtpCard};
use crate::raf;
use crate::recipe::{self, Recipe};
use crate::shot;
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

struct Session {
    /// Numéro de la prochaine transaction PTP.
    transaction: u32,
    /// Le RAF resté dans l'appareil et ses réglages de prise de vue.
    uploaded: Option<(PathBuf, Vec<u8>)>,
}

static SESSION: Mutex<Session> = Mutex::new(Session { transaction: 0, uploaded: None });

fn text<'a>(request: &'a Value, key: &str) -> Result<&'a str, String> {
    request[key].as_str().ok_or_else(|| format!("missing {key}"))
}

fn number(request: &Value, key: &str) -> u64 {
    request[key].as_u64().unwrap_or(0)
}

fn recipe_of(request: &Value) -> Result<Recipe, String> {
    serde_json::from_value(request["recipe"].clone()).map_err(|e| e.to_string())
}

fn described(recipes: Vec<(u16, Recipe)>) -> Value {
    recipes.into_iter().map(|(slot, r)| json!({ "slot": slot, "summary": r.summary(), "recipe": r })).collect()
}

fn library() -> Value {
    recipe::load_library().into_iter().map(|r| json!({ "summary": r.summary(), "recipe": r })).collect()
}

/// Les conditions et les réglages de la prise de vue, avec la recette connue
/// (appareil ou « Mes recettes ») qui leur correspond.
fn taken(info: raf::Info) -> Value {
    let slots = recipe::load_slots();
    let library = recipe::load_library();
    let all = slots.iter().map(|(_, r)| r).chain(&library);
    let matched = shot::closest(&info.shot, all).and_then(|(i, differences)| {
        let (name, source) = match slots.get(i) {
            Some((slot, r)) => (r.name.clone(), format!("C{slot}")),
            None => (library.get(i - slots.len())?.name.clone(), tr("My recipes", "Mes recettes").into()),
        };
        Some(json!({ "name": name, "source": source, "differences": differences }))
    });
    json!({
        "exposure": info.exposure, "lens": info.lens, "camera": info.camera, "date": info.date,
        "recipe": info.shot, "summary": info.shot.summary(), "match": matched,
    })
}

/// Le recadrage demandé ; aucun par défaut.
fn edit_of(request: &Value) -> Result<Edit, String> {
    match &request["edit"] {
        Value::Null => Ok(Edit::default()),
        edit => serde_json::from_value(edit.clone()).map_err(|e| e.to_string()),
    }
}

/// L'image redressée et recadrée.
fn edited(image: image::DynamicImage, edit: &Edit) -> image::DynamicImage {
    edit::crop(&edit::rotate(image, edit), edit.frame)
}

/// Le poids et la taille probables du JPEG dans chaque format. `sample` est un
/// rendu plus petit de la même photo (aperçu développé, ou image intégrée au
/// RAF) : il est réellement compressé, puis rapporté à la taille `full`.
fn estimate(sample: &[u8], full: (u32, u32), formats: &[Output], edit: &Edit) -> Result<Vec<Value>, String> {
    let whole = raf::decode_upright(sample)?;
    let seen = whole.width().max(whole.height()).max(1);
    // De l'échantillon aux dimensions de l'appareil.
    let scale = full.0.max(full.1) as f64 / seen as f64;
    let density = sample.len() as f64 / (whole.width() as f64 * whole.height() as f64);
    let image = edited(whole, edit);
    let (width, height) = ((image.width() as f64 * scale).round() as u32, (image.height() as f64 * scale).round() as u32);
    let (long, short) = (width.max(height), width.min(height));
    let shown = image.width().max(image.height());
    // Le fichier de l'appareil comprime un peu moins que ces rendus réduits :
    // facteurs relevés sur un X-T4.
    let richer = if seen < 3500 { 1.25 } else { 1.45 };
    let camera = density * (long as f64 * short as f64) * richer;
    formats
        .iter()
        .map(|format| {
            let edge = format.long_edge.map_or(long, |e| e.min(long));
            let other = (short as f64 * edge as f64 / long as f64).round() as u32;
            // Une image recadrée est toujours réécrite.
            let bytes = if edit.is_identity() && format.keeps(camera as usize, long, short) {
                camera
            } else {
                // Sans la limite de poids : elle ne fait que plafonner le résultat.
                let free = Output { max_mb: None, ..format.clone() };
                let mut bytes = free.encode(&image, &[])?.len() as f64;
                if edge > shown {
                    bytes *= (edge as f64 / shown as f64).powi(2);
                }
                if format.metadata {
                    bytes += 60_000.0;
                }
                format.max_mb.map_or(bytes, |mb| bytes.min(mb as f64 * 950_000.0))
            };
            let (width, height) = if image.height() > image.width() { (other, edge) } else { (edge, other) };
            Ok(json!({ "bytes": bytes as u64, "width": width, "height": height }))
        })
        .collect()
}

/// Écrit le JPEG de l'appareil au format demandé, avec les règles du Mac.
fn write_as(jpeg: &[u8], edit: &Edit, output: &Output, out: &Path) -> Result<(), String> {
    let io = |e: std::io::Error| tf!("can't write the file: {e}", "écriture impossible : {e}");
    let folder = out.with_extension("export");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(io)?;
    let written = edit::write_export(jpeg, Path::new("photo.RAF"), &folder, edit, output)?;
    std::fs::rename(written, out).map_err(io)?;
    std::fs::remove_dir(&folder).map_err(io)
}

/// Les listes de réglages, dans la langue choisie.
fn choices() -> Value {
    let list = |c: recipe::Choices| c.iter().map(|&(code, en, fr)| json!([code, tr(en, fr)])).collect::<Vec<_>>();
    json!({
        "film": list(recipe::FILMS),
        "dr": list(recipe::DYNAMIC_RANGES),
        "grain": list(recipe::GRAINS),
        "strength": list(recipe::STRENGTHS),
        "wb": list(recipe::WHITE_BALANCES),
        "nr": list(recipe::NOISE_REDUCTION),
        "space": list(recipe::COLOR_SPACES),
        "monochrome": recipe::FILMS.iter().filter(|f| recipe::is_monochrome(f.0)).map(|f| f.0).collect::<Vec<_>>(),
        "kelvin": recipe::WB_KELVIN_CODE,
        "presets": Output::default().presets().into_iter().map(|(name, output)| json!([name, output])).collect::<Vec<_>>(),
    })
}

pub fn handle(pipe: Option<&dyn Pipe>, request: &str) -> Result<Value, String> {
    let request: Value = serde_json::from_str(request).map_err(|e| e.to_string())?;
    match text(&request, "cmd")? {
        "init" => {
            #[cfg(target_os = "android")]
            let _ = recipe::ANDROID_DATA.set(PathBuf::from(text(&request, "dir")?));
            lang::set_french(request["french"].as_bool().unwrap_or(false));
            Ok(choices())
        }
        "library" => Ok(library()),
        "save_library" => {
            let recipes: Vec<Recipe> = serde_json::from_value(request["recipes"].clone()).map_err(|e| e.to_string())?;
            recipe::save_library(&recipes)?;
            Ok(library())
        }
        "known_slots" => Ok(described(recipe::load_slots())),
        // La photo de prise de vue d'un RAF, pour l'afficher sans appareil.
        "preview" => {
            let jpeg = raf::jpeg_bytes(Path::new(text(&request, "raf")?))?;
            let info = raf::info(&jpeg);
            let image = raf::decode_upright(&jpeg)?;
            let edge = number(&request, "edge") as u32;
            image.thumbnail(edge, edge).to_rgb8().save(text(&request, "out")?).map_err(|e| e.to_string())?;
            Ok(json!({ "exposure": info.exposure, "camera": info.camera, "date": info.date }))
        }
        "estimate" => {
            let sample = raf::jpeg_bytes(Path::new(text(&request, "sample")?))?;
            let formats: Vec<Output> = serde_json::from_value(request["formats"].clone()).map_err(|e| e.to_string())?;
            let full = (number(&request, "width") as u32, number(&request, "height") as u32);
            Ok(Value::Array(estimate(&sample, full, &formats, &edit_of(&request)?)?))
        }
        // Une image recadrée, pour l'afficher telle qu'elle sera enregistrée.
        "crop" => {
            let jpeg = std::fs::read(text(&request, "picture")?).map_err(|e| e.to_string())?;
            let image = edited(raf::decode_upright(&jpeg)?, &edit_of(&request)?);
            image.to_rgb8().save(text(&request, "out")?).map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        // De quoi imiter `to` sur une image développée avec `from`.
        "look" => {
            let read = |key: &str| serde_json::from_value::<Recipe>(request[key].clone()).unwrap_or_default();
            let (shot, from, to) = (read("shot"), read("from"), read("to"));
            let look = approx::look(&shot, &from, &to)
                .map(|l| json!({ "r": l.curves[0].to_vec(), "g": l.curves[1].to_vec(), "b": l.curves[2].to_vec(), "saturation": l.saturation }));
            Ok(json!({ "same_film": approx::same_film(&shot, &from, &to), "look": look }))
        }
        "shot" => Ok(taken(raf::info(&raf::jpeg_bytes(Path::new(text(&request, "raf")?))?))),
        cmd => {
            let pipe = pipe.ok_or_else(|| tr("no camera connected", "aucun appareil connecté").to_string())?;
            let mut session = SESSION.lock().map_err(|_| "internal error".to_string())?;
            let transaction = Cell::new(session.transaction);
            let result = camera(cmd, &request, &Ptp::new(pipe, &transaction), &mut session.uploaded);
            session.transaction = transaction.get();
            result
        }
    }
}

fn card_file(request: &Value) -> CardFile {
    CardFile {
        id: number(request, "id"),
        name: request["name"].as_str().unwrap_or_default().to_string(),
        size: number(request, "size"),
        date: 0.0,
        width: number(request, "width") as u32,
        height: number(request, "height") as u32,
    }
}

fn camera(cmd: &str, request: &Value, t: &Ptp, uploaded: &mut Option<(PathBuf, Vec<u8>)>) -> Result<Value, String> {
    match cmd {
        "connect" => {
            *uploaded = None;
            t.open()?;
            let info = t.call(0x1001, &[], None)?;
            Ok(json!({ "model": ptp::model(&info), "convert": fuji::can_convert(t)? }))
        }
        "slots" => {
            let slots = fuji::read_slots(t)?;
            recipe::save_slots(&slots);
            Ok(described(slots))
        }
        "write_slot" => {
            let slot = number(request, "slot") as u16;
            let missing = fuji::write_slot(t, slot, &recipe_of(request)?, backups::save)?;
            Ok(json!({ "missing": missing }))
        }
        "reorder_slots" => {
            let order: Vec<u16> = serde_json::from_value(request["order"].clone()).map_err(|e| e.to_string())?;
            fuji::reorder_slots(t, &order, backups::save)?;
            Ok(Value::Null)
        }
        "restore_slot" => {
            let slot = number(request, "slot") as u16;
            let backup = backups::latest(slot).ok_or_else(|| tf!("no backup of C{slot}", "aucune sauvegarde de C{slot}"))?;
            fuji::restore_slot(t, &backup)?;
            Ok(Value::Null)
        }
        "list_card" => Ok(ptp::photos(t)?
            .into_iter()
            .map(|(id, o)| json!({ "id": id, "name": o.name, "size": o.size, "width": o.width, "height": o.height, "date": o.date }))
            .collect()),
        "thumbnail" => {
            let file = card_file(request);
            let image = card::thumbnail(&PtpCard(t, file.size), &file)?;
            image.to_rgb8().save(text(request, "out")?).map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "import" => {
            let file = card_file(request);
            let folder = Path::new(text(request, "folder")?);
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            let path = card::import(&PtpCard(t, file.size), &file, folder, &mut |_| true)?;
            Ok(json!({ "path": path }))
        }
        // Développe un RAF avec une recette et écrit le JPEG dans `out`.
        "develop" => {
            let raf = PathBuf::from(text(request, "raf")?);
            let recipe = recipe_of(request)?;
            if uploaded.as_ref().is_none_or(|u| u.0 != raf) {
                *uploaded = None;
                let bytes = std::fs::read(&raf).map_err(|e| tf!("can't read the file: {e}", "lecture impossible : {e}"))?;
                fuji::upload(t, &bytes)?;
                *uploaded = Some((raf, fuji::shot_profile(t)?));
            }
            let mut profile = uploaded.as_ref().map(|u| u.1.clone()).unwrap_or_default();
            fuji::patch_profile(&mut profile, &recipe)?;
            let jpeg = fuji::convert(t, &profile, request["full"].as_bool().unwrap_or(false)).inspect_err(|_| *uploaded = None)?;
            let out = Path::new(text(request, "out")?);
            // La taille que l'appareil produit, pour les estimations suivantes.
            let size = image::ImageReader::new(std::io::Cursor::new(&jpeg)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
            match &request["output"] {
                Value::Null => std::fs::write(out, jpeg).map_err(|e| tf!("can't write the file: {e}", "écriture impossible : {e}"))?,
                output => write_as(&jpeg, &edit_of(request)?, &serde_json::from_value(output.clone()).map_err(|e| e.to_string())?, out)?,
            }
            Ok(size.map_or(Value::Null, |(width, height)| json!({ "width": width, "height": height })))
        }
        _ => Err(format!("unknown command {cmd}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_format_is_estimated_lighter() {
        let picture = image::RgbImage::from_fn(600, 400, |x, y| image::Rgb([(x * 7) as u8, (y * 3) as u8, ((x ^ y) * 5) as u8]));
        let mut sample = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut sample).encode_image(&picture).unwrap();
        let best = Output::default();
        let small = Output { recompress: true, quality: 80, long_edge: Some(300), ..best.clone() };
        let light = Output { max_mb: Some(0.001), ..small.clone() };
        let found = estimate(&sample, (6000, 4000), &[best.clone(), small, light], &Edit::default()).unwrap();
        let bytes: Vec<u64> = found.iter().map(|f| f["bytes"].as_u64().unwrap()).collect();
        assert!(bytes[0] > bytes[1] && bytes[2] <= 950, "{bytes:?}");
        assert_eq!((found[0]["width"].as_u64(), found[1]["height"].as_u64()), (Some(6000), Some(200)));
    }

    #[test]
    fn a_crop_applies_to_the_saved_file_and_its_estimate() {
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode_image(&image::RgbImage::new(600, 400)).unwrap();
        // Le même format que celui envoyé par Crop.kt.
        let request = json!({ "edit": { "quarters": 1, "angle": 0.0, "frame": { "x": 0.0, "y": 0.0, "w": 1.0, "h": 0.5 } } });
        let edit = edit_of(&request).unwrap();
        let out = std::env::temp_dir().join(format!("xrawcore-crop-{}.jpg", std::process::id()));
        write_as(&jpeg, &edit, &Output::default(), &out).unwrap();
        assert_eq!(image::image_dimensions(&out).unwrap(), (400, 300));
        std::fs::remove_file(out).unwrap();
        let found = estimate(&jpeg, (6000, 4000), &[Output::default()], &edit).unwrap();
        assert_eq!((found[0]["width"].as_u64(), found[0]["height"].as_u64()), (Some(4000), Some(3000)));
    }
}
