//! Les commandes Fuji : recettes C1–C7 et développement d'un RAW par l'appareil.

use crate::lang::tr;

use super::{Transport, PTP_OK};
use crate::recipe::{is_monochrome, Recipe, WB_KELVIN_CODE};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const GET_OBJECT_HANDLES: u16 = 0x1007;
const GET_OBJECT_INFO: u16 = 0x1008;
const GET_OBJECT: u16 = 0x1009;
const DELETE_OBJECT: u16 = 0x100B;
const GET_PROP: u16 = 0x1015;
const SET_PROP: u16 = 0x1016;
const SEND_OBJECT_INFO: u16 = 0x900C;
const SEND_OBJECT: u16 = 0x900D;

const PROP_START_CONVERSION: u16 = 0xD183;
const PROP_PROFILE: u16 = 0xD185;
const PROP_SLOT: u16 = 0xD18C;
const PROP_SLOT_NAME: u16 = 0xD18D;

const RAF_FORMAT: u16 = 0xF802;
const SLOTS: u16 = 7;

/// Position de chaque réglage dans le profil (entiers de 4 octets après 0x201).
mod field {
    pub const EXPOSURE: usize = 4;
    pub const DR: usize = 5;
    pub const DR_PRIORITY: usize = 6;
    pub const FILM: usize = 7;
    pub const GRAIN: usize = 8;
    pub const CHROME: usize = 9;
    pub const WB_SHOOT: usize = 10;
    pub const WB: usize = 11;
    pub const WB_R: usize = 12;
    pub const WB_B: usize = 13;
    pub const WB_KELVIN: usize = 14;
    pub const HIGHLIGHT: usize = 15;
    pub const SHADOW: usize = 16;
    pub const COLOR: usize = 17;
    pub const SHARPNESS: usize = 18;
    pub const NR: usize = 19;
    pub const COLOR_SPACE: usize = 21;
    pub const MONO_WC: usize = 22;
    pub const SMOOTH_SKIN: usize = 23;
    pub const CHROME_BLUE: usize = 24;
    pub const MONO_MG: usize = 25;
    pub const CLARITY: usize = 26;
}
const PARAMS_AT: usize = 0x201;

/// Écrit la recette dans le profil renvoyé par l'appareil, sans toucher au reste.
/// `shot_dr` : la plage dynamique notée dans le fichier.
pub fn patch_profile(profile: &mut [u8], r: &Recipe, shot_dr: Option<i32>) -> Result<(), String> {
    if profile.len() < PARAMS_AT + 4 {
        return Err(tf!("unexpected development profile ({} bytes)", "profil de développement inattendu ({} octets)", profile.len()));
    }
    let count = u16::from_le_bytes([profile[0], profile[1]]) as usize;
    let available = count.min((profile.len() - PARAMS_AT) / 4);
    // Un RAW ne se développe pas au-delà de la plage dynamique de sa prise de
    // vue : il n'a pas la réserve, et l'appareil rend une image verte.
    let at = PARAMS_AT + field::DR * 4;
    let taken = profile.get(at..at + 4).and_then(|b| b.try_into().ok()).map(i32::from_le_bytes);
    let most = [taken, shot_dr].into_iter().flatten().filter(|v| matches!(v, 100 | 200 | 400)).min();
    let mut set = |index: usize, value: Option<i32>| {
        if let Some(v) = value
            && index < available {
                let at = PARAMS_AT + index * 4;
                profile[at..at + 4].copy_from_slice(&v.to_le_bytes());
            }
    };
    set(field::EXPOSURE, r.exposure);
    set(field::DR, r.dr.map(|dr| most.map_or(dr, |most| dr.min(most))));
    set(field::DR_PRIORITY, r.dr_priority);
    set(field::FILM, r.film);
    set(field::GRAIN, r.grain);
    set(field::CHROME, r.chrome);
    set(field::CHROME_BLUE, r.chrome_blue);
    set(field::SMOOTH_SKIN, r.smooth_skin);
    // « 2 » : appliquer la balance ci-dessous au lieu de celle de la prise de vue.
    if r.wb.is_some() {
        set(field::WB_SHOOT, Some(2));
    }
    set(field::WB, r.wb);
    set(field::WB_R, r.wb_r);
    set(field::WB_B, r.wb_b);
    set(field::WB_KELVIN, r.wb_kelvin);
    set(field::HIGHLIGHT, r.highlight);
    set(field::SHADOW, r.shadow);
    set(field::COLOR, r.color);
    set(field::SHARPNESS, r.sharpness);
    set(field::CLARITY, r.clarity);
    set(field::MONO_WC, r.mono_wc);
    set(field::MONO_MG, r.mono_mg);
    set(field::NR, r.nr);
    set(field::COLOR_SPACE, r.color_space);
    Ok(())
}

fn ptp_string(data: &[u8]) -> String {
    let Some(&n) = data.first() else { return String::new() };
    let units: Vec<u16> = data[1..]
        .as_chunks::<2>().0.iter()
        .take(n as usize)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&c| c != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn get_prop(t: &dyn Transport, prop: u16) -> Result<Vec<u8>, String> {
    t.call(GET_PROP, &[prop as u32], None)
}

fn set_prop(t: &dyn Transport, prop: u16, value: &[u8]) -> Result<(), String> {
    t.call(SET_PROP, &[prop as u32], Some(value)).map(|_| ())
}

fn int_prop(t: &dyn Transport, prop: u16) -> Option<i32> {
    let d = get_prop(t, prop).ok()?;
    match d.len() {
        2 => Some(i16::from_le_bytes([d[0], d[1]]) as i32),
        4 => Some(i32::from_le_bytes([d[0], d[1], d[2], d[3]])),
        1 => Some(d[0] as i32),
        _ => None,
    }
}

/// Une propriété non signée : les codes de balance des blancs dépassent 0x8000.
fn uint_prop(t: &dyn Transport, prop: u16) -> Option<i32> {
    int_prop(t, prop).map(|v| if v < 0 { v & 0xFFFF } else { v })
}

/// Vrai si l'appareil est en mode conversion RAW. En mode lecteur de carte,
/// les réglages C1 à C7 n'existent pas.
pub fn can_convert(t: &dyn Transport) -> Result<bool, String> {
    Ok(t.command(GET_PROP, &[PROP_SLOT as u32], None)?.code == super::PTP_OK)
}

/// Lit les recettes enregistrées dans l'appareil (C1 à C7).
pub fn read_slots(t: &dyn Transport) -> Result<Vec<(u16, Recipe)>, String> {
    let before = uint_prop(t, PROP_SLOT);
    let mut slots = Vec::new();
    for slot in 1..=SLOTS {
        if set_prop(t, PROP_SLOT, &slot.to_le_bytes()).is_err() {
            break;
        }
        let name = get_prop(t, PROP_SLOT_NAME).map(|d| ptp_string(&d)).unwrap_or_default();
        let s = |p| int_prop(t, p);
        let u = |p| uint_prop(t, p);
        // Un réglage hors des valeurs connues est laissé « comme à la prise de vue ».
        let within = |v: Option<i32>, lo: i32, hi: i32| v.filter(|v| (lo..=hi).contains(v));
        let wb = u(0xD199);
        let film = within(u(0xD192), 1, 20);
        let mono = film.is_some_and(crate::recipe::is_monochrome);
        let recipe = Recipe {
            name: if name.trim().is_empty() { format!("C{slot}") } else { name },
            film,
            dr: u(0xD190).filter(|v| matches!(v, 100 | 200 | 400)),
            dr_priority: u(0xD191),
            // 6 et 7 sont aussi « sans grain ».
            grain: within(u(0xD195), 1, 7).map(|g| if g >= 6 { 1 } else { g }),
            chrome: within(u(0xD196), 1, 3),
            chrome_blue: within(u(0xD197), 1, 3),
            smooth_skin: within(u(0xD198), 1, 3),
            wb,
            wb_r: within(s(0xD19A), -9, 9),
            wb_b: within(s(0xD19B), -9, 9),
            wb_kelvin: if wb == Some(crate::recipe::WB_KELVIN_CODE) { within(u(0xD19C), 2500, 10000) } else { None },
            highlight: within(s(0xD19D), -20, 40),
            shadow: within(s(0xD19E), -20, 40),
            color: within(s(0xD19F), -40, 40).filter(|_| !mono),
            sharpness: within(s(0xD1A0), -40, 40),
            clarity: within(s(0xD1A2), -50, 50),
            mono_wc: within(s(0xD193), -180, 180).filter(|_| mono),
            mono_mg: within(s(0xD194), -180, 180).filter(|_| mono),
            nr: u(0xD1A1).filter(|v| v % 0x1000 == 0 && (0..=0x8000).contains(v)),
            color_space: within(u(0xD1A4), 1, 2),
            exposure: None,
        };
        slots.push((slot, recipe));
    }
    if let Some(b) = before {
        let _ = set_prop(t, PROP_SLOT, &(b as u16).to_le_bytes());
    }
    if slots.is_empty() {
        return Err(tr("this camera returned no recipes", "cet appareil n'a pas renvoyé de recettes").into());
    }
    Ok(slots)
}

/// Les propriétés d'un emplacement C1–C7, dans l'ordre où elles sont écrites,
/// après le numéro et le nom.
const SLOT_PROPS: [u16; 24] = [
    0xD18E, 0xD18F, 0xD190, 0xD191, 0xD192, 0xD193, 0xD194, 0xD195, 0xD196, 0xD197, 0xD198, 0xD199,
    0xD19C, 0xD19A, 0xD19B, 0xD19D, 0xD19E, 0xD19F, 0xD1A0, 0xD1A1, 0xD1A2, 0xD1A3, 0xD1A4, 0xD1A5,
];
pub const SLOT_NAME_LENGTH: usize = 25;

/// Le contenu d'un emplacement tel que l'appareil le donne, pour le rétablir.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct SlotBackup {
    pub slot: u16,
    pub name: Vec<u8>,
    pub values: Vec<(u16, Vec<u8>)>,
}

/// Le nom tel que l'appareil peut l'afficher : sans accents, 25 caractères.
pub fn slot_name(name: &str) -> String {
    let plain = name.chars().map(|c| match c {
        'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'À' | 'Â' => 'A',
        'É' | 'È' | 'Ê' => 'E',
        '’' => '\'',
        c => c,
    });
    plain.filter(|c| c.is_ascii() && !c.is_ascii_control()).take(SLOT_NAME_LENGTH).collect()
}

fn to_ptp_string(text: &str) -> Vec<u8> {
    if text.is_empty() {
        return vec![0];
    }
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let mut data = vec![units.len() as u8];
    data.extend(units.iter().flat_map(|u| u.to_le_bytes()));
    data
}

/// Ce que la recette met dans un emplacement. Ce qu'elle ne précise pas est
/// remis au neutre ; la simulation, la plage dynamique et l'espace
/// colorimétrique, eux, restent.
fn slot_values(r: &Recipe, film_now: Option<i32>) -> Vec<(u16, i32)> {
    let mono = r.film.or(film_now).is_some_and(is_monochrome);
    let priority = r.dr_priority.unwrap_or(0);
    let wb = r.wb.unwrap_or(2);
    let free = priority == 0;
    let entries: [(u16, Option<i32>); 19] = [
        // Sans valeur (« auto » sur l'appareil), la plage dynamique reste.
        (0xD190, r.dr.filter(|_| free)),
        (0xD191, Some(priority)),
        (0xD192, r.film),
        (0xD193, mono.then(|| r.mono_wc.unwrap_or(0))),
        (0xD194, mono.then(|| r.mono_mg.unwrap_or(0))),
        (0xD195, Some(r.grain.unwrap_or(1))),
        (0xD196, Some(r.chrome.unwrap_or(1))),
        (0xD197, Some(r.chrome_blue.unwrap_or(1))),
        (0xD198, Some(r.smooth_skin.unwrap_or(1))),
        (0xD199, Some(wb)),
        (0xD19C, (wb == WB_KELVIN_CODE).then(|| r.wb_kelvin.unwrap_or(5600))),
        (0xD19A, Some(r.wb_r.unwrap_or(0))),
        (0xD19B, Some(r.wb_b.unwrap_or(0))),
        (0xD19D, free.then(|| r.highlight.unwrap_or(0))),
        (0xD19E, free.then(|| r.shadow.unwrap_or(0))),
        (0xD19F, (!mono).then(|| r.color.unwrap_or(0))),
        (0xD1A0, Some(r.sharpness.unwrap_or(0))),
        (0xD1A1, Some(r.nr.unwrap_or(0x2000))),
        (0xD1A2, Some(r.clarity.unwrap_or(0))),
    ];
    let space = r.color_space.map(|v| (0xD1A4, Some(v)));
    entries.into_iter().chain(space).filter_map(|(p, v)| Some((p, v?))).collect()
}

fn select_slot(t: &dyn Transport, slot: u16) -> Result<(), String> {
    set_prop(t, PROP_SLOT, &slot.to_le_bytes())?;
    // Ne jamais écrire dans un autre emplacement que celui demandé.
    if uint_prop(t, PROP_SLOT) != Some(slot as i32) {
        return Err(tf!("the camera did not select C{slot}", "l'appareil n'a pas sélectionné C{slot}"));
    }
    Ok(())
}

/// Exécute `work` puis remet la sélection d'emplacement comme avant.
fn in_slot<T>(t: &dyn Transport, slot: u16, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let before = uint_prop(t, PROP_SLOT);
    let result = select_slot(t, slot).and_then(|_| work());
    if let Some(b) = before {
        let _ = set_prop(t, PROP_SLOT, &(b as u16).to_le_bytes());
    }
    result
}

/// Vrai si ce réglage n'a pas d'objet avec le reste du contenu (couleur d'un
/// noir et blanc, kelvins d'une balance automatique…) : l'appareil le refuse.
fn unused(prop: u16, values: &[(u16, Vec<u8>)]) -> bool {
    let value = |p: u16| values.iter().find(|v| v.0 == p).and_then(|v| Some(u16::from_le_bytes([*v.1.first()?, *v.1.get(1)?]) as i32));
    let mono = value(0xD192).is_some_and(is_monochrome);
    match prop {
        0xD19F => mono,
        0xD193 | 0xD194 => !mono,
        0xD19C => value(0xD199) != Some(WB_KELVIN_CODE),
        0xD190 | 0xD19D | 0xD19E => value(0xD191).is_some_and(|v| v != 0),
        _ => false,
    }
}

/// Met ce contenu dans l'emplacement sélectionné ; rend le nombre de refus.
fn put_back(t: &dyn Transport, backup: &SlotBackup) -> usize {
    let mut refused = usize::from(set_prop(t, PROP_SLOT_NAME, &backup.name).is_err());
    let write = |(prop, value): &&(u16, Vec<u8>)| set_prop(t, *prop, value).is_err();
    // Certains réglages n'en acceptent un autre qu'une fois celui-ci changé :
    // les refusés ont un second essai.
    let again: Vec<_> = backup.values.iter().filter(write).collect();
    for entry @ (prop, value) in again.into_iter().filter(write) {
        // Refusé mais déjà à sa valeur, ou sans objet : rien de perdu.
        if get_prop(t, *prop).ok().as_ref() != Some(value) && !unused(entry.0, &backup.values) {
            refused += 1;
        }
    }
    refused
}

/// L'ordre de `count` emplacements quand celui en `from` prend la place `to` et
/// que les autres se décalent.
pub fn moved(count: u16, from: u16, to: u16) -> Vec<u16> {
    let mut order: Vec<u16> = (1..=count).collect();
    if (1..=count).contains(&from) && (1..=count).contains(&to) {
        order.remove(from as usize - 1);
        order.insert(to as usize - 1, from);
    }
    order
}

/// Range les emplacements : `order[i]` est celui dont le contenu va en C(i+1).
/// `keep` reçoit d'abord chaque emplacement qui va changer ; au moindre refus,
/// tous reprennent leur ancien contenu.
pub fn reorder_slots(t: &dyn Transport, order: &[u16], mut keep: impl FnMut(&SlotBackup) -> Result<(), String>) -> Result<(), String> {
    let count = order.len() as u16;
    if count > SLOTS || !(1..=count).all(|s| order.contains(&s)) {
        return Err(tr("unknown slot", "emplacement inconnu").into());
    }
    let changes: Vec<(u16, u16)> = (1..).zip(order.iter().copied()).filter(|(to, from)| to != from).collect();
    let before = uint_prop(t, PROP_SLOT);
    let mut run = || {
        // Tout lire et sauvegarder avant d'écrire quoi que ce soit.
        let mut old = std::collections::HashMap::new();
        for &(slot, _) in &changes {
            select_slot(t, slot)?;
            let content = contents(t, slot)?;
            keep(&content)?;
            old.insert(slot, content);
        }
        for (done, &(to, from)) in changes.iter().enumerate() {
            let new = SlotBackup { slot: to, ..old[&from].clone() };
            if select_slot(t, to).map(|_| put_back(t, &new)) != Ok(0) {
                let lost = changes[..=done].iter().filter(|(slot, _)| select_slot(t, *slot).is_err() || put_back(t, &old[slot]) > 0).count();
                return Err(match lost {
                    0 => tr("the camera refused the new order; your recipes are as they were", "l'appareil a refusé le nouvel ordre ; vos recettes sont comme avant"),
                    _ => tr("the new order failed halfway: use “Restore previous setting” on the changed slots", "le classement a échoué en route : utilisez « Rétablir l'ancien réglage » sur les emplacements modifiés"),
                }
                .to_string());
            }
        }
        Ok(())
    };
    let result = run();
    if let Some(b) = before {
        let _ = set_prop(t, PROP_SLOT, &(b as u16).to_le_bytes());
    }
    result
}

/// Le contenu actuel de l'emplacement sélectionné.
fn contents(t: &dyn Transport, slot: u16) -> Result<SlotBackup, String> {
    let name = get_prop(t, PROP_SLOT_NAME)?;
    let values = SLOT_PROPS.iter().filter_map(|&p| Some((p, get_prop(t, p).ok()?))).collect();
    Ok(SlotBackup { slot, name, values })
}

/// Lit tel quel le contenu d'un emplacement.
pub fn read_slot(t: &dyn Transport, slot: u16) -> Result<SlotBackup, String> {
    in_slot(t, slot, || contents(t, slot))
}

/// Écrit la recette dans l'emplacement. `keep` reçoit d'abord son contenu
/// actuel ; si l'appareil refuse un réglage, ce contenu est rétabli. Rend les
/// réglages demandés que cet appareil n'a pas.
pub fn write_slot(t: &dyn Transport, slot: u16, r: &Recipe, keep: impl FnOnce(&SlotBackup) -> Result<(), String>) -> Result<Vec<&'static str>, String> {
    if !(1..=SLOTS).contains(&slot) {
        return Err(tr("unknown slot", "emplacement inconnu").into());
    }
    in_slot(t, slot, || {
        let backup = contents(t, slot)?;
        keep(&backup)?;
        let film_now = int_prop(t, 0xD192);
        let wanted = slot_values(r, film_now);
        let mut refused = Vec::new();
        let mut missing = Vec::new();
        if set_prop(t, PROP_SLOT_NAME, &to_ptp_string(&slot_name(&r.name))).is_err() {
            refused.push(tr("name", "nom").to_string());
        }
        for &prop in &SLOT_PROPS {
            let Some(&(_, value)) = wanted.iter().find(|w| w.0 == prop) else { continue };
            // Un réglage que l'emplacement ne contient pas n'existe pas sur ce modèle.
            if !backup.values.iter().any(|v| v.0 == prop) {
                match prop {
                    0xD198 if value > 1 => missing.push(tr("smooth skin", "peau lisse")),
                    0xD1A4 => missing.push(tr("color space", "espace colorimétrique")),
                    _ => {}
                }
                continue;
            }
            let bytes = (value as u16).to_le_bytes();
            let sent = set_prop(t, prop, &bytes).is_ok();
            let read = get_prop(t, prop).ok();
            // Le grain « sans » a trois codes.
            let same = read.as_deref() == Some(&bytes[..]) || (prop == 0xD195 && value == 1 && matches!(int_prop(t, prop), Some(1 | 6 | 7)));
            if !sent && !same || sent && !same {
                refused.push(format!("0x{prop:04X}"));
            }
        }
        if refused.is_empty() {
            return Ok(missing);
        }
        let left = put_back(t, &backup);
        let state = if left == 0 { tr("the previous setting was restored", "l'ancien réglage a été rétabli").to_string() } else { tf!("{left} setting(s) could not be restored: check C{slot} on the camera", "{left} réglage(s) n'ont pas pu être rétablis : vérifiez C{slot} sur l'appareil") };
        Err(tf!("the camera refused {}; {state}", "l'appareil a refusé {} ; {state}", refused.join(", ")))
    })
}

/// Remet dans l'emplacement un contenu sauvegardé.
pub fn restore_slot(t: &dyn Transport, backup: &SlotBackup) -> Result<(), String> {
    in_slot(t, backup.slot, || match put_back(t, backup) {
        0 => Ok(()),
        n => Err(tf!("{n} setting(s) refused: check C{} on the camera", "{n} réglage(s) refusés : vérifiez C{} sur l'appareil", backup.slot)),
    })
}

fn handles(t: &dyn Transport) -> Result<Vec<u32>, String> {
    let d = t.call(GET_OBJECT_HANDLES, &[0xFFFF_FFFF, 0, 0], None)?;
    Ok(d.as_chunks::<4>().0.iter()
        .skip(1)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect())
}

/// Jeu de données « ObjectInfo » annonçant le RAF envoyé à l'appareil.
pub fn raf_object_info(size: usize) -> Vec<u8> {
    let mut info = vec![0u8; 0x72];
    info[4..6].copy_from_slice(&RAF_FORMAT.to_le_bytes());
    info[8..12].copy_from_slice(&(size as u32).to_le_bytes());
    let name = "FUP_FILE.dat\0";
    info[0x34] = name.len() as u8;
    for (i, c) in name.encode_utf16().enumerate() {
        info[0x35 + i * 2..0x37 + i * 2].copy_from_slice(&c.to_le_bytes());
    }
    info
}

/// Envoie le RAF à l'appareil. Il reste dans l'appareil pour plusieurs rendus.
pub fn upload(t: &dyn Transport, raf: &[u8]) -> Result<(), String> {
    for h in handles(t).unwrap_or_default() {
        let _ = t.command(DELETE_OBJECT, &[h, 0], None);
    }
    t.call(SEND_OBJECT_INFO, &[0, 0, 0], Some(&raf_object_info(raf.len())))
        .and_then(|_| t.call(SEND_OBJECT, &[], Some(raf)))
        .map_err(|e| tf!("{e}. The RAF must come from the same model as the connected camera.", "{e}. Le RAF doit venir du même modèle que l'appareil branché."))?;
    Ok(())
}

/// Développe le RAF déjà envoyé avec ce profil et rend l'image.
/// `full` : qualité finale ; sinon aperçu rapide.
pub fn convert(t: &dyn Transport, profile: &[u8], full: bool) -> Result<Vec<u8>, String> {
    set_prop(t, PROP_PROFILE, profile)?;
    set_prop(t, PROP_START_CONVERSION, &u16::from(full).to_le_bytes())?;

    let (poll, timeout) = if full { (100, 60_000) } else { (50, 30_000) };
    let start = Instant::now();
    let handle = loop {
        if let Some(&h) = handles(t)?.first() {
            break h;
        }
        if start.elapsed() > Duration::from_millis(timeout) {
            return Err(tr("the camera did not finish developing in time", "l'appareil n'a pas terminé le développement à temps").into());
        }
        std::thread::sleep(Duration::from_millis(poll));
    };
    let _ = t.command(GET_OBJECT_INFO, &[handle], None);
    let image = t.command(GET_OBJECT, &[handle], None)?;
    let _ = t.command(DELETE_OBJECT, &[handle, 0], None);
    if image.code != PTP_OK || image.data.is_empty() {
        return Err(tf!("no picture received (response 0x{:04X})", "image non reçue (réponse 0x{:04X})", image.code));
    }
    Ok(image.data)
}

/// Le profil « tel qu'à la prise de vue » du RAF envoyé.
pub fn shot_profile(t: &dyn Transport) -> Result<Vec<u8>, String> {
    get_prop(t, PROP_PROFILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recipe_only_changes_its_own_fields() {
        let mut profile = vec![0u8; 0x275];
        profile[0] = 29;
        let recipe = Recipe { film: Some(11), wb: Some(32775), highlight: Some(-15), ..Default::default() };
        patch_profile(&mut profile, &recipe, None).unwrap();
        let at = |i: usize| i32::from_le_bytes(profile[0x201 + i * 4..0x205 + i * 4].try_into().unwrap());
        assert_eq!((at(7), at(10), at(11), at(15)), (11, 2, 32775, -15));
        assert_eq!((at(4), at(8), at(16)), (0, 0, 0));
    }

    #[test]
    fn the_dynamic_range_never_exceeds_the_shot() {
        let dr = |taken: i32, shot: Option<i32>, wanted: i32| {
            let mut profile = vec![0u8; 0x275];
            profile[0] = 29;
            profile[0x201 + 5 * 4..0x205 + 5 * 4].copy_from_slice(&taken.to_le_bytes());
            patch_profile(&mut profile, &Recipe { dr: Some(wanted), ..Default::default() }, shot).unwrap();
            i32::from_le_bytes(profile[0x201 + 5 * 4..0x205 + 5 * 4].try_into().unwrap())
        };
        assert_eq!((dr(200, Some(200), 400), dr(200, None, 400), dr(0, Some(200), 400)), (200, 200, 200));
        assert_eq!((dr(400, Some(400), 200), dr(200, Some(200), 100), dr(0, None, 400)), (200, 100, 400));
    }

    /// Un appareil à sept emplacements qui refuse éventuellement une propriété.
    #[derive(Default)]
    struct Fake {
        slots: std::cell::RefCell<std::collections::HashMap<(u16, u16), Vec<u8>>>,
        selected: std::cell::Cell<u16>,
        refuses: Option<u16>,
        lacks: Option<u16>,
        /// Comme l'appareil : pas de couleur sur un noir et blanc.
        strict: bool,
    }

    impl Transport for Fake {
        fn command(&self, code: u16, params: &[u32], data: Option<&[u8]>) -> Result<crate::camera::Reply, String> {
            let prop = params[0] as u16;
            let mut answer = crate::camera::Reply { code: PTP_OK, data: Vec::new() };
            let key = (self.selected.get(), prop);
            match (code, data) {
                _ if self.lacks == Some(prop) => answer.code = 0x200A,
                (SET_PROP, Some(d)) if prop == PROP_SLOT => self.selected.set(u16::from_le_bytes([d[0], d[1]])),
                (SET_PROP, Some(_)) if self.refuses == Some(prop) => answer.code = 0x201C,
                (SET_PROP, Some(_)) if self.strict && prop == 0xD19F && self.slots.borrow().get(&(key.0, 0xD192)).is_some_and(|f| is_monochrome(f[0] as i32)) => answer.code = 0x201C,
                (SET_PROP, Some(d)) => drop(self.slots.borrow_mut().insert(key, d.to_vec())),
                _ if prop == PROP_SLOT => answer.data = self.selected.get().to_le_bytes().to_vec(),
                _ => answer.data = self.slots.borrow().get(&key).cloned().unwrap_or(vec![0, 0]),
            }
            Ok(answer)
        }
    }

    #[test]
    fn a_slot_is_written_saved_and_restored() {
        let t = Fake { lacks: Some(0xD198), ..Default::default() };
        t.selected.set(2);
        t.slots.borrow_mut().insert((3, PROP_SLOT_NAME), to_ptp_string("Ancienne"));
        t.slots.borrow_mut().insert((3, 0xD192), vec![11, 0]);
        let recipe = Recipe { name: "Été doré à la très longue appellation".into(), film: Some(15), shadow: Some(-10), ..Default::default() };
        let recipe = Recipe { smooth_skin: Some(2), ..recipe };
        let mut saved = None;
        let missing = write_slot(&t, 3, &recipe, |b| {
            saved = Some(b.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(missing, ["smooth skin"]);
        let at = |p| t.slots.borrow().get(&(3, p)).cloned();
        assert_eq!(ptp_string(&at(PROP_SLOT_NAME).unwrap()), "Ete dore a la tres longue");
        assert_eq!(at(0xD19E), Some((-10i16).to_le_bytes().to_vec()));
        // Monochrome : pas de couleur ; la sélection est remise.
        assert_eq!((at(0xD19F), t.selected.get()), (None, 2));
        restore_slot(&t, &saved.unwrap()).unwrap();
        assert_eq!(ptp_string(&at(PROP_SLOT_NAME).unwrap()), "Ancienne");
        assert_eq!(at(0xD192), Some(vec![11, 0]));
    }

    #[test]
    fn a_refused_setting_leaves_the_slot_as_it_was() {
        let t = Fake { refuses: Some(0xD196), ..Default::default() };
        t.slots.borrow_mut().insert((1, PROP_SLOT_NAME), to_ptp_string("Ancienne"));
        t.slots.borrow_mut().insert((1, 0xD192), vec![11, 0]);
        let recipe = Recipe { name: "Neuve".into(), film: Some(2), chrome: Some(3), ..Default::default() };
        let error = write_slot(&t, 1, &recipe, |_| Ok(())).unwrap_err();
        assert!(error.contains("0xD196") && error.contains("restored"), "{error}");
        assert_eq!(ptp_string(&t.slots.borrow()[&(1, PROP_SLOT_NAME)]), "Ancienne");
        assert_eq!(t.slots.borrow()[&(1, 0xD192)], vec![11, 0]);
        // Sans sauvegarde, rien n'est écrit.
        assert!(write_slot(&t, 1, &recipe, |_| Err("disque plein".into())).is_err());
        assert_eq!(ptp_string(&t.slots.borrow()[&(1, PROP_SLOT_NAME)]), "Ancienne");
    }

    #[test]
    fn the_announced_file_has_the_expected_layout() {
        let info = raf_object_info(0x0102_0304);
        assert_eq!(info.len(), 114);
        assert_eq!(&info[4..6], &[0x02, 0xF8]);
        assert_eq!(&info[8..12], &[4, 3, 2, 1]);
        assert_eq!(&info[0x34..0x37], &[13, b'F', 0]);
    }

    #[test]
    fn slots_are_reordered_with_their_whole_content() {
        assert_eq!(moved(4, 3, 1), [3, 1, 2, 4]);
        assert_eq!(moved(4, 1, 3), [2, 3, 1, 4]);
        let filled = |t: &Fake| {
            for (slot, name, film, color) in [(1u16, "Un", 11u8, 10u8), (2, "Deux", 15, 0), (3, "Trois", 2, 20)] {
                let mut slots = t.slots.borrow_mut();
                slots.insert((slot, PROP_SLOT_NAME), to_ptp_string(name));
                slots.insert((slot, 0xD192), vec![film, 0]);
                slots.insert((slot, 0xD19F), vec![color, 0]);
            }
        };
        let names = |t: &Fake| [1, 2, 3].map(|s| ptp_string(&t.slots.borrow()[&(s, PROP_SLOT_NAME)]));

        let t = Fake { strict: true, ..Default::default() };
        filled(&t);
        t.selected.set(2);
        let mut saved = Vec::new();
        reorder_slots(&t, &moved(3, 3, 1), |b| {
            saved.push(b.slot);
            Ok(())
        })
        .unwrap();
        assert_eq!(names(&t), ["Trois", "Un", "Deux"]);
        assert_eq!((saved, t.selected.get()), (vec![1, 2, 3], 2));
        assert_eq!(t.slots.borrow()[&(2, 0xD19F)], vec![10, 0]);

        // Un refus : tout reste comme avant.
        let t = Fake { refuses: Some(0xD192), ..Default::default() };
        filled(&t);
        assert!(reorder_slots(&t, &[2, 1, 3], |_| Ok(())).is_err());
        assert_eq!(names(&t), ["Un", "Deux", "Trois"]);
        assert!(reorder_slots(&t, &[1, 1, 3], |_| Ok(())).is_err());
    }
}
