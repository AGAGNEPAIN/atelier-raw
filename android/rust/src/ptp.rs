//! PTP sur USB, et les photos de la carte lues par les commandes standard.
//! Sur Mac, c'est le système qui fait ce travail.

use crate::camera::card::Card;
use crate::camera::{PTP_OK, Reply, Transport};
use crate::lang::tr;
use std::cell::Cell;
use std::io::Write;
use std::path::Path;

/// Les deux canaux « bulk » du câble. `read` rend ce que l'appareil a envoyé
/// en une fois.
pub trait Pipe {
    fn write(&self, data: &[u8]) -> Result<(), String>;
    fn read(&self) -> Result<Vec<u8>, String>;
}

const COMMAND: u16 = 1;
const DATA: u16 = 2;
const RESPONSE: u16 = 3;
const HEADER: usize = 12;
const SESSION_ALREADY_OPEN: u16 = 0x201E;

pub struct Ptp<'a> {
    pipe: &'a dyn Pipe,
    transaction: &'a Cell<u32>,
}

fn container(kind: u16, code: u16, transaction: u32, payload: &[u8]) -> Vec<u8> {
    let mut c = Vec::with_capacity(HEADER + payload.len());
    c.extend(((HEADER + payload.len()) as u32).to_le_bytes());
    c.extend(kind.to_le_bytes());
    c.extend(code.to_le_bytes());
    c.extend(transaction.to_le_bytes());
    c.extend(payload);
    c
}

fn unreadable() -> String {
    tr("unreadable answer from the camera", "réponse illisible de l'appareil").into()
}

impl<'a> Ptp<'a> {
    pub fn new(pipe: &'a dyn Pipe, transaction: &'a Cell<u32>) -> Self {
        Ptp { pipe, transaction }
    }

    /// Ouvre la session ; une session déjà ouverte est gardée.
    pub fn open(&self) -> Result<(), String> {
        self.transaction.set(0);
        match self.command(0x1002, &[1], None)?.code {
            PTP_OK | SESSION_ALREADY_OPEN => Ok(()),
            code => Err(tf!("the camera refused the connection (0x{code:04X})", "l'appareil a refusé la connexion (0x{code:04X})")),
        }
    }

    /// Un conteneur entier, même arrivé en plusieurs morceaux.
    fn receive(&self) -> Result<(u16, u16, Vec<u8>), String> {
        let mut data = Vec::new();
        // Un transfert vide peut suivre des données dont la taille tombe juste.
        for _ in 0..3 {
            data = self.pipe.read()?;
            if !data.is_empty() {
                break;
            }
        }
        if data.len() < HEADER {
            return Err(unreadable());
        }
        let length = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
        let kind = u16::from_le_bytes([data[4], data[5]]);
        let code = u16::from_le_bytes([data[6], data[7]]);
        if !(HEADER..=256 << 20).contains(&length) {
            return Err(unreadable());
        }
        while data.len() < length {
            let more = self.pipe.read()?;
            if more.is_empty() {
                return Err(unreadable());
            }
            data.extend(more);
        }
        data.truncate(length);
        data.drain(..HEADER);
        Ok((kind, code, data))
    }
}

impl Transport for Ptp<'_> {
    fn command(&self, op: u16, params: &[u32], out: Option<&[u8]>) -> Result<Reply, String> {
        let transaction = self.transaction.get();
        self.transaction.set(transaction.wrapping_add(1));
        let params: Vec<u8> = params.iter().flat_map(|p| p.to_le_bytes()).collect();
        self.pipe.write(&container(COMMAND, op, transaction, &params))?;
        if let Some(out) = out {
            self.pipe.write(&container(DATA, op, transaction, out))?;
        }
        let (mut kind, mut code, mut payload) = self.receive()?;
        let mut data = Vec::new();
        if kind == DATA {
            data = std::mem::take(&mut payload);
            (kind, code, _) = self.receive()?;
        }
        if kind != RESPONSE {
            return Err(unreadable());
        }
        Ok(Reply { data, code })
    }
}

/// Une chaîne PTP : sa longueur puis des caractères sur deux octets.
pub fn string(data: &[u8], at: &mut usize) -> Option<String> {
    let count = *data.get(*at)? as usize;
    let bytes = data.get(*at + 1..*at + 1 + count * 2)?;
    *at += 1 + count * 2;
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    Some(String::from_utf16_lossy(&units))
}

fn word(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Le modèle, lu dans la fiche de l'appareil (DeviceInfo).
pub fn model(info: &[u8]) -> Option<String> {
    let mut at = 8;
    string(info, &mut at)?; // extensions
    at += 2; // mode
    for _ in 0..5 {
        at += 4 + word(info, at) as usize * 2;
    }
    string(info, &mut at)?; // fabricant
    string(info, &mut at)
}

/// Un fichier de la carte, tel que l'appareil le décrit (ObjectInfo).
pub struct Object {
    pub size: u64,
    pub width: u32,
    pub height: u32,
    pub name: String,
    /// « AAAAMMJJThhmmss ».
    pub date: String,
}

pub fn object(info: &[u8]) -> Option<Object> {
    let mut at = 52;
    let name = string(info, &mut at)?;
    let date = string(info, &mut at).unwrap_or_default();
    Some(Object { size: word(info, 8) as u64, width: word(info, 26), height: word(info, 30), name, date })
}

fn list(data: &[u8]) -> Vec<u32> {
    data.as_chunks::<4>().0.iter().skip(1).map(|c| word(c, 0)).collect()
}

/// Toutes les photos de la carte, la plus récente d'abord.
pub fn photos(t: &dyn Transport) -> Result<Vec<(u32, Object)>, String> {
    let mut photos = Vec::new();
    for storage in list(&t.call(0x1004, &[], None)?) {
        for handle in list(&t.call(0x1007, &[storage, 0, 0], None)?) {
            let Some(o) = object(&t.call(0x1008, &[handle], None)?) else { continue };
            if crate::raf::is_supported(Path::new(&o.name)) {
                photos.push((handle, o));
            }
        }
    }
    photos.sort_by(|a, b| b.1.date.cmp(&a.1.date).then_with(|| b.1.name.cmp(&a.1.name)));
    Ok(photos)
}

/// La carte vue par PTP : l'identifiant d'un fichier est sa poignée.
pub struct PtpCard<'a>(pub &'a dyn Transport, pub u64);

impl Card for PtpCard<'_> {
    fn read(&self, id: u64, offset: u64, length: u64) -> Result<Vec<u8>, String> {
        self.0.call(0x101B, &[id as u32, offset as u32, length as u32], None)
    }

    fn download(&self, id: u64, folder: &Path, name: &str, progress: &mut dyn FnMut(f32) -> bool) -> Result<(), String> {
        let size = self.1;
        let fail = |e: std::io::Error| tf!("can't write the file: {e}", "écriture impossible : {e}");
        let mut file = std::fs::File::create(folder.join(name)).map_err(fail)?;
        let mut at = 0;
        while at < size {
            let part = self.read(id, at, (size - at).min(1 << 20))?;
            if part.is_empty() {
                return Err(crate::camera::card::stalled().into());
            }
            file.write_all(&part).map_err(fail)?;
            at += part.len() as u64;
            if !progress(at as f32 / size as f32) {
                return Err(tr("stopped", "arrêté").into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Fake {
        sent: RefCell<Vec<Vec<u8>>>,
        answers: RefCell<VecDeque<Vec<u8>>>,
    }

    impl Pipe for Fake {
        fn write(&self, data: &[u8]) -> Result<(), String> {
            self.sent.borrow_mut().push(data.to_vec());
            Ok(())
        }
        fn read(&self) -> Result<Vec<u8>, String> {
            self.answers.borrow_mut().pop_front().ok_or_else(|| "end".into())
        }
    }

    #[test]
    fn data_split_over_several_transfers_is_put_back_together() {
        let fake = Fake::default();
        let data = container(DATA, 0x1009, 0, &[7; 40]);
        fake.answers.borrow_mut().extend([data[..16].to_vec(), data[16..].to_vec(), Vec::new(), container(RESPONSE, PTP_OK, 0, &[])]);
        let transaction = Cell::new(0);
        let reply = Ptp::new(&fake, &transaction).command(0x1009, &[5], None).unwrap();
        assert_eq!((reply.code, reply.data), (PTP_OK, vec![7; 40]));
        assert_eq!(fake.sent.borrow()[0], [16, 0, 0, 0, 1, 0, 9, 0x10, 0, 0, 0, 0, 5, 0, 0, 0]);
        assert_eq!(transaction.get(), 1);
    }

    #[test]
    fn a_file_description_is_read() {
        let mut info = vec![0; 52];
        info[8..12].copy_from_slice(&1234u32.to_le_bytes());
        for text in ["A.RAF", "20261227T101500"] {
            info.push(text.len() as u8 + 1);
            info.extend(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        let o = object(&info).unwrap();
        assert_eq!((o.name.as_str(), o.size, o.date.as_str()), ("A.RAF", 1234, "20261227T101500"));
    }
}
