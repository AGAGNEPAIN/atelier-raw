//! Les photos de la carte, vues en mode « USB CARD READER » : vignettes,
//! aperçu et copie vers l'ordinateur. Uniquement des lectures : rien n'est
//! jamais écrit ni effacé sur la carte.

use crate::lang::tr;

use image::DynamicImage;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

/// L'appareil ne répond plus : inutile de continuer la copie.
pub fn stalled() -> &'static str {
    tr("the camera stopped responding", "l'appareil ne répond plus")
}
/// Le début d'une photo : assez pour l'Exif et sa vignette.
const HEAD: u64 = 72 << 10;

#[derive(Clone)]
pub struct CardFile {
    /// Unique pour toute la durée de l'application.
    pub id: u64,
    pub name: String,
    pub size: u64,
    /// Secondes depuis 1970.
    pub date: f64,
    pub width: u32,
    pub height: u32,
}

/// Lecture d'une partie d'un fichier de la carte.
pub trait Card {
    fn read(&self, id: u64, offset: u64, length: u64) -> Result<Vec<u8>, String>;
    /// Copie le fichier entier dans `folder/name`. `progress` reçoit la part
    /// déjà copiée (0 à 1) et répond `false` pour arrêter.
    fn download(&self, id: u64, folder: &Path, name: &str, progress: &mut dyn FnMut(f32) -> bool) -> Result<(), String>;
}

fn read_exact(card: &dyn Card, file: &CardFile, offset: u64, length: u64) -> Result<Vec<u8>, String> {
    let data = card.read(file.id, offset, length)?;
    if data.len() as u64 != length {
        return Err(tr("the card was not read completely", "lecture incomplète de la carte").into());
    }
    Ok(data)
}

/// Position et longueur du JPEG d'une photo (le fichier entier s'il n'est pas un RAF).
fn jpeg_span(head: &[u8], file: &CardFile) -> Result<(u64, u64), String> {
    if !head.starts_with(b"FUJIFILMCCD-RAW") {
        return Ok((0, file.size));
    }
    let word = |at: usize| head.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64);
    match (word(84), word(88)) {
        (Some(o), Some(l)) if l > 0 && l <= 64 << 20 && o + l <= file.size => Ok((o, l)),
        _ => Err(tr("RAF without an embedded image", "RAF sans image intégrée").into()),
    }
}

/// La vignette enregistrée dans l'Exif, à l'endroit et sans bandes noires.
pub fn thumbnail(card: &dyn Card, file: &CardFile) -> Result<DynamicImage, String> {
    let head = read_exact(card, file, 0, HEAD.min(file.size))?;
    let (offset, _) = jpeg_span(&head, file)?;
    let jpeg = head.get(offset as usize..).ok_or(tr("unreadable photo", "photo illisible"))?;
    let x = exif::Reader::new().read_from_container(&mut Cursor::new(jpeg)).map_err(|e| e.to_string())?;
    let field = |tag, ifd| x.get_field(tag, ifd).and_then(|f| f.value.get_uint(0));
    let start = field(exif::Tag::JPEGInterchangeFormat, exif::In::THUMBNAIL);
    let length = field(exif::Tag::JPEGInterchangeFormatLength, exif::In::THUMBNAIL);
    let bytes = start
        .zip(length)
        .and_then(|(s, l)| x.buf().get(s as usize..s as usize + l as usize))
        .ok_or(tr("no thumbnail", "pas de vignette"))?;
    let mut img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    // La vignette est en 4:3 : on retire les bandes autour d'une photo 3:2.
    if file.width > 0 && file.height > 0 {
        let ratio = file.width.max(file.height) as f32 / file.width.min(file.height) as f32;
        let (w, h) = (img.width(), img.height());
        let kept = (w as f32 / ratio).round() as u32;
        if kept < h {
            img = img.crop_imm(0, (h - kept) / 2, w, kept);
        }
    }
    Ok(match field(exif::Tag::Orientation, exif::In::PRIMARY) {
        Some(3) => img.rotate180(),
        Some(6) => img.rotate90(),
        Some(8) => img.rotate270(),
        _ => img,
    })
}

/// Le JPEG complet de la prise de vue, sans rapatrier le RAW.
pub fn photo_jpeg(card: &dyn Card, file: &CardFile) -> Result<Vec<u8>, String> {
    let head = read_exact(card, file, 0, 92.min(file.size))?;
    let (offset, length) = jpeg_span(&head, file)?;
    read_exact(card, file, offset, length)
}

/// Vrai si `path` est déjà une copie de ce fichier : même taille et même début
/// (la date de prise de vue y est ; des RAF non compressés ont tous la même taille).
fn same_photo(card: &dyn Card, file: &CardFile, path: &Path) -> bool {
    if std::fs::metadata(path).map(|m| m.len()).ok() != Some(file.size) {
        return false;
    }
    let n = HEAD.min(file.size);
    let mut local = vec![0; n as usize];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut local)).is_ok()
        && read_exact(card, file, 0, n).is_ok_and(|head| head == local)
}

/// Copie une photo dans `folder` sans jamais remplacer un fichier. Une photo
/// déjà copiée est passée, ce qui permet de reprendre une copie interrompue.
pub fn import(
    card: &dyn Card,
    file: &CardFile,
    folder: &Path,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<PathBuf, String> {
    let io = |e: std::io::Error| tf!("can't write the file: {e}", "écriture impossible : {e}");
    // Le nom vient de la carte : on n'en garde que la dernière partie.
    let name = Path::new(&file.name).file_name().ok_or(tr("invalid file name", "nom de fichier invalide"))?;
    let stem = Path::new(name).file_stem().unwrap_or(name).to_string_lossy().into_owned();
    let ext = Path::new(name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut target = folder.join(name);
    let mut n = 2;
    while target.exists() {
        if same_photo(card, file, &target) {
            return Ok(target);
        }
        target = folder.join(format!("{stem}-{n}{ext}"));
        n += 1;
    }
    // La copie se fait à part : un fichier incomplet n'apparaît jamais.
    let work = folder.join(".xrawlab-copie");
    let part = work.join(name);
    std::fs::create_dir_all(&work).map_err(io)?;
    let _ = std::fs::remove_file(&part);
    let result = card
        .download(file.id, &work, &name.to_string_lossy(), progress)
        .and_then(|()| match std::fs::metadata(&part).map_err(io)?.len() == file.size {
            true => std::fs::rename(&part, &target).map_err(io),
            false => Err(tr("incomplete copy", "copie incomplète").into()),
        });
    let _ = std::fs::remove_file(&part);
    let _ = std::fs::remove_dir(&work);
    result.map(|()| target)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(Vec<u8>);

    impl Card for Fake {
        fn read(&self, _: u64, offset: u64, length: u64) -> Result<Vec<u8>, String> {
            Ok(self.0[offset as usize..(offset + length) as usize].to_vec())
        }

        fn download(&self, _: u64, folder: &Path, name: &str, progress: &mut dyn FnMut(f32) -> bool) -> Result<(), String> {
            std::fs::write(folder.join(name), &self.0).unwrap();
            if progress(1.0) { Ok(()) } else { Err("arrêté".into()) }
        }
    }

    #[test]
    fn import_never_overwrites_and_skips_copies() {
        let dir = std::env::temp_dir().join(format!("xrawlab-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = |size| CardFile { id: 1, name: "../DSCF0001.RAF".into(), size, date: 0.0, width: 0, height: 0 };
        let first = Fake(vec![1; 9 << 20]);
        let other = Fake(vec![2; 9 << 20]);
        let a = import(&first, &file(9 << 20), &dir, &mut |_| true).unwrap();
        assert_eq!(a, dir.join("DSCF0001.RAF"));
        assert_eq!(import(&first, &file(9 << 20), &dir, &mut |_| true).unwrap(), a);
        let b = import(&other, &file(9 << 20), &dir, &mut |_| true).unwrap();
        assert_eq!(b, dir.join("DSCF0001-2.RAF"));
        assert_eq!(std::fs::read(&a).unwrap(), first.0);
        // Un arrêt ne laisse rien derrière lui.
        let third = Fake(vec![3; 9 << 20]);
        assert!(import(&third, &file(9 << 20), &dir, &mut |_| false).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
