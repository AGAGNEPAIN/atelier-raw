//! Transport PTP par le service ImageCaptureCore de macOS.
//! Les objets Apple vivent sur le fil principal ;
//! les autres fils y déposent leurs commandes et attendent la réponse.

use crate::lang::tr;

use super::card::{self, Card, CardFile};
use super::{Reply, Transport};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSProgress, NSString, NSURL};
use std::path::Path;
use objc2_image_capture_core::*;
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FUJI_VENDOR: i32 = 0x04CB;

/// Ce que les autres fils savent de la connexion.
#[derive(Default, Clone)]
pub struct Status {
    pub name: Option<String>,
    pub ready: bool,
    pub error: Option<String>,
    /// Change à chaque branchement ou débranchement.
    pub generation: u64,
    /// Les photos de la carte (mode « lecteur de carte » seulement).
    pub files: Arc<Vec<CardFile>>,
    /// Avancement de la lecture de la carte, en %.
    pub listing: u8,
}

pub type Shared = Arc<Mutex<Status>>;

thread_local! {
    // Gardés en vie tant que l'application tourne (fil principal seulement).
    static DEVICE: RefCell<Option<Retained<ICCameraDevice>>> = const { RefCell::new(None) };
    static FILES: RefCell<Vec<(u64, Retained<ICCameraFile>)>> = const { RefCell::new(Vec::new()) };
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    static KEEP: RefCell<Option<(Retained<ICDeviceBrowser>, Retained<Delegate>)>> = const { RefCell::new(None) };
}

struct Ivars {
    status: Shared,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl ICDeviceBrowserDelegate for Delegate {
        #[unsafe(method(deviceBrowser:didAddDevice:moreComing:))]
        fn did_add(&self, _browser: &ICDeviceBrowser, device: &ICDevice, _more: bool) {
            if unsafe { device.usbVendorID() } != FUJI_VENDOR {
                return;
            }
            let name = unsafe { device.name() }.map(|n| n.to_string()).unwrap_or_else(|| tr("Fujifilm camera", "Appareil Fujifilm").into());
            let Ok(camera) = device.retain_self().downcast::<ICCameraDevice>() else { return };
            unsafe {
                camera.setDelegate(Some(ProtocolObject::from_ref(self)));
                camera.requestOpenSession();
            }
            DEVICE.with(|d| *d.borrow_mut() = Some(camera));
            let mut s = self.ivars().status.lock().unwrap();
            s.name = Some(name);
            s.ready = false;
            s.error = None;
        }

        #[unsafe(method(deviceBrowser:didRemoveDevice:moreGoing:))]
        fn did_remove(&self, _browser: &ICDeviceBrowser, device: &ICDevice, _more: bool) {
            if unsafe { device.usbVendorID() } != FUJI_VENDOR {
                return;
            }
            self.lost();
        }
    }

    unsafe impl ICDeviceDelegate for Delegate {
        #[unsafe(method(device:didOpenSessionWithError:))]
        fn did_open(&self, _device: &ICDevice, error: Option<&NSError>) {
            let mut s = self.ivars().status.lock().unwrap();
            match error {
                Some(e) => s.error = Some(e.localizedDescription().to_string()),
                None => {
                    s.ready = true;
                    s.generation += 1;
                }
            }
        }

        #[unsafe(method(device:didCloseSessionWithError:))]
        fn did_close(&self, _device: &ICDevice, _error: Option<&NSError>) {
            let mut s = self.ivars().status.lock().unwrap();
            s.ready = false;
        }

        #[unsafe(method(didRemoveDevice:))]
        fn removed(&self, _device: &ICDevice) {
            self.lost();
        }
    }

    unsafe impl ICCameraDeviceDelegate for Delegate {
        #[unsafe(method(cameraDevice:didAddItems:))]
        fn items_added(&self, c: &ICCameraDevice, items: &NSArray<ICCameraItem>) {
            self.add(c, items);
        }
        #[unsafe(method(cameraDevice:didRemoveItems:))]
        fn items_removed(&self, _c: &ICCameraDevice, items: &NSArray<ICCameraItem>) {
            self.remove(items);
        }
        #[unsafe(method(cameraDevice:didRenameItems:))]
        fn items_renamed(&self, _c: &ICCameraDevice, _i: &NSObject) {}
        #[unsafe(method(cameraDeviceDidChangeCapability:))]
        fn capability(&self, _c: &ICCameraDevice) {}
        #[unsafe(method(cameraDevice:didReceivePTPEvent:))]
        fn ptp_event(&self, _c: &ICCameraDevice, _d: &NSData) {}
        #[unsafe(method(cameraDevice:didReceiveThumbnail:forItem:error:))]
        fn thumbnail(&self, _c: &ICCameraDevice, _t: *mut NSObject, _i: &NSObject, _e: *mut NSError) {}
        #[unsafe(method(cameraDevice:didReceiveMetadata:forItem:error:))]
        fn metadata(&self, _c: &ICCameraDevice, _m: *mut NSObject, _i: &NSObject, _e: *mut NSError) {}
        #[unsafe(method(cameraDeviceDidRemoveAccessRestriction:))]
        fn restriction_removed(&self, _c: &ICDevice) {}
        #[unsafe(method(cameraDeviceDidEnableAccessRestriction:))]
        fn restriction_enabled(&self, _c: &ICDevice) {}
        #[unsafe(method(deviceDidBecomeReadyWithCompleteContentCatalog:))]
        fn catalog(&self, _c: &ICDevice) {
            DEVICE.with(|d| {
                if let Some(c) = d.borrow().as_ref() {
                    if let Some(files) = unsafe { c.mediaFiles() } {
                        self.add(c, &files);
                    }
                }
            });
            self.ivars().status.lock().unwrap().listing = 100;
        }
    }
);

impl Delegate {
    fn lost(&self) {
        DEVICE.with(|d| *d.borrow_mut() = None);
        FILES.with(|f| f.borrow_mut().clear());
        let mut s = self.ivars().status.lock().unwrap();
        let generation = s.generation + 1;
        *s = Status { generation, ..Default::default() };
    }

    /// Ajoute à la liste les photos encore inconnues.
    fn add(&self, camera: &ICCameraDevice, items: &NSArray<ICCameraItem>) {
        FILES.with(|known| {
            let mut known = known.borrow_mut();
            let mut s = self.ivars().status.lock().unwrap();
            let mut new = Vec::new();
            for i in 0..items.count() {
                let Ok(file) = items.objectAtIndex(i).downcast::<ICCameraFile>() else { continue };
                let name = unsafe { file.name() }.map(|n| n.to_string()).unwrap_or_default();
                if !crate::raf::is_supported(std::path::Path::new(&name))
                    || known.iter().any(|(_, k)| std::ptr::eq::<ICCameraFile>(&**k, &*file))
                {
                    continue;
                }
                let id = NEXT_ID.with(|n| n.replace(n.get() + 1));
                new.push(unsafe {
                    CardFile {
                        id,
                        name,
                        size: file.fileSize().max(0) as u64,
                        date: file.creationDate().map(|d| d.timeIntervalSince1970()).unwrap_or(0.0),
                        width: file.width().max(0) as u32,
                        height: file.height().max(0) as u32,
                    }
                });
                known.push((id, file));
            }
            if !new.is_empty() {
                Arc::make_mut(&mut s.files).extend(new);
            }
            if s.listing < 100 {
                s.listing = unsafe { camera.contentCatalogPercentCompleted() }.min(99) as u8;
            }
        });
    }

    fn remove(&self, items: &NSArray<ICCameraItem>) {
        FILES.with(|known| {
            let mut known = known.borrow_mut();
            let mut gone = Vec::new();
            for i in 0..items.count() {
                let item = items.objectAtIndex(i);
                let address = Retained::as_ptr(&item) as usize;
                known.retain(|(id, k)| {
                    let same = Retained::as_ptr(k) as usize == address;
                    if same {
                        gone.push(*id);
                    }
                    !same
                });
            }
            if !gone.is_empty() {
                let mut s = self.ivars().status.lock().unwrap();
                Arc::make_mut(&mut s.files).retain(|f| !gone.contains(&f.id));
            }
        });
    }
}

trait RetainSelf {
    fn retain_self(&self) -> Retained<ICDevice>;
}

impl RetainSelf for ICDevice {
    fn retain_self(&self) -> Retained<ICDevice> {
        // SAFETY : `self` est un objet Objective-C vivant.
        unsafe { Retained::retain(self as *const ICDevice as *mut ICDevice) }.expect("appareil non nul")
    }
}

/// À appeler une fois, sur le fil principal, avec une boucle d'événements active.
pub fn start_browsing() -> Shared {
    let status: Shared = Arc::default();
    let Some(mtm) = MainThreadMarker::new() else { return status };
    let delegate = Delegate::alloc(mtm).set_ivars(Ivars { status: status.clone() });
    let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
    unsafe {
        let browser = ICDeviceBrowser::init(ICDeviceBrowser::alloc());
        browser.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        browser.setBrowsedDeviceTypeMask(ICDeviceTypeMask(
            ICDeviceTypeMask::Camera.0 | ICDeviceLocationTypeMask::Local.0,
        ));
        browser.start();
        KEEP.with(|k| *k.borrow_mut() = Some((browser, delegate)));
    }
    status
}

/// Fait tourner la boucle du fil principal (mode diagnostic, sans fenêtre).
pub fn pump(duration: Duration) {
    use objc2_foundation::{NSDate, NSRunLoop};
    let until = NSDate::dateWithTimeIntervalSinceNow(duration.as_secs_f64());
    NSRunLoop::currentRunLoop().runUntilDate(&until);
}

/// Utilisable depuis un fil de travail uniquement (jamais le fil principal).
pub struct IccTransport;

impl Transport for IccTransport {
    fn command(&self, op: u16, params: &[u32], out: Option<&[u8]>) -> Result<Reply, String> {
        // Conteneur PTP « commande » : longueur, type 1, code, transaction, paramètres.
        let mut cmd = Vec::with_capacity(12 + params.len() * 4);
        cmd.extend_from_slice(&((12 + params.len() * 4) as u32).to_le_bytes());
        cmd.extend_from_slice(&1u16.to_le_bytes());
        cmd.extend_from_slice(&op.to_le_bytes());
        cmd.extend_from_slice(&0u32.to_le_bytes());
        for p in params {
            cmd.extend_from_slice(&p.to_le_bytes());
        }
        let out = out.map(<[u8]>::to_vec);
        let (tx, rx) = mpsc::channel::<Result<(Vec<u8>, Vec<u8>), String>>();

        DispatchQueue::main().exec_async(move || {
            DEVICE.with(|d| {
                let device = d.borrow();
                let Some(device) = device.as_ref() else {
                    let _ = tx.send(Err(tr("no camera connected", "aucun appareil connecté").into()));
                    return;
                };
                let command = NSData::with_bytes(&cmd);
                let data = out.as_deref().map(NSData::with_bytes);
                let done = tx.clone();
                let block = RcBlock::new(move |a: NonNull<NSData>, b: NonNull<NSData>, error: *mut NSError| {
                    // macOS passe « nil » quand il n'y a pas de données, malgré la
                    // déclaration : `black_box` empêche de supposer le contraire.
                    let bytes = |p: NonNull<NSData>| {
                        // SAFETY : nul ou objet valide pendant l'exécution du bloc.
                        unsafe { std::hint::black_box(p.as_ptr()).as_ref() }.map(NSData::to_vec).unwrap_or_default()
                    };
                    // SAFETY : nulle ou erreur valide pendant l'exécution du bloc.
                    let result = match unsafe { error.as_ref() } {
                        Some(e) => Err(e.localizedDescription().to_string()),
                        None => Ok((bytes(a), bytes(b))),
                    };
                    let _ = done.send(result);
                });
                unsafe { device.requestSendPTPCommand_outData_completion(&command, data.as_deref(), &block) };
            });
        });

        let (a, b) = rx
            .recv_timeout(Duration::from_secs(120))
            .map_err(|_| tr("the camera is not responding", "l'appareil ne répond pas").to_string())??;
        // L'ordre (données, réponse) n'est pas le même selon la version de macOS :
        // la réponse est le conteneur de type 3.
        let is_response = |v: &[u8]| {
            v.len() >= 12
                && v.len() <= 32
                && u32::from_le_bytes([v[0], v[1], v[2], v[3]]) as usize == v.len()
                && u16::from_le_bytes([v[4], v[5]]) == 3
        };
        let (data, response) = if is_response(&b) { (a, b) } else { (b, a) };
        if !is_response(&response) {
            return Err(tr("unreadable answer from the camera", "réponse illisible de l'appareil").into());
        }
        Ok(Reply { data, code: u16::from_le_bytes([response[6], response[7]]) })
    }
}

/// Lecture des fichiers de la carte, depuis un fil de travail uniquement.
#[derive(Clone, Copy)]
pub struct IccCard;

impl Card for IccCard {
    fn read(&self, id: u64, offset: u64, length: u64) -> Result<Vec<u8>, String> {
        let (tx, rx) = mpsc::channel::<Result<Vec<u8>, String>>();
        DispatchQueue::main().exec_async(move || {
            FILES.with(|f| {
                let files = f.borrow();
                let Some((_, file)) = files.iter().find(|(i, _)| *i == id) else {
                    let _ = tx.send(Err(tr("the photo is no longer available on the camera", "la photo n'est plus accessible sur l'appareil").into()));
                    return;
                };
                let done = tx.clone();
                let block = RcBlock::new(move |data: *mut NSData, error: *mut NSError| {
                    // SAFETY : nuls ou objets valides pendant l'exécution du bloc.
                    let result = match unsafe { (data.as_ref(), error.as_ref()) } {
                        (_, Some(e)) => Err(e.localizedDescription().to_string()),
                        (Some(d), None) => Ok(d.to_vec()),
                        (None, None) => Err(tr("nothing to read on the card", "rien à lire sur la carte").into()),
                    };
                    let _ = done.send(result);
                });
                unsafe { file.requestReadDataAtOffset_length_completion(offset as _, length as _, &block) };
            });
        });
        rx.recv_timeout(Duration::from_secs(60)).map_err(|_| tr("the camera is not responding", "l'appareil ne répond pas").to_string())?
    }

    // Le téléchargement de macOS (celui de « Transfert d'images ») : bien plus
    // sûr sur des centaines de photos que des lectures par morceaux.
    fn download(&self, id: u64, folder: &Path, name: &str, progress: &mut dyn FnMut(f32) -> bool) -> Result<(), String> {
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        let (started_tx, started_rx) = mpsc::channel::<Option<Progress>>();
        let (folder, name) = (folder.to_string_lossy().into_owned(), name.to_owned());
        DispatchQueue::main().exec_async(move || {
            FILES.with(|f| {
                let files = f.borrow();
                let Some((_, file)) = files.iter().find(|(i, _)| *i == id) else {
                    let _ = tx.send(Err(tr("the photo is no longer available on the camera", "la photo n'est plus accessible sur l'appareil").into()));
                    return;
                };
                let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&folder), true);
                let name = NSString::from_str(&name);
                let values: [&AnyObject; 2] = [&url, &name];
                // SAFETY : clés d'options fournies par le système.
                let keys = unsafe { [ICDownloadsDirectoryURL, ICSaveAsFilename] };
                let options = NSDictionary::from_slices(&keys, &values);
                let done = tx.clone();
                let block = RcBlock::new(move |_saved: *mut NSString, error: *mut NSError| {
                    // SAFETY : nulle ou erreur valide pendant l'exécution du bloc.
                    let result = match unsafe { error.as_ref() } {
                        Some(e) => Err(e.localizedDescription().to_string()),
                        None => Ok(()),
                    };
                    let _ = done.send(result);
                });
                let started = unsafe { file.requestDownloadWithOptions_completion(Some(&options), &block) };
                let _ = started_tx.send(started.map(Progress));
            });
        });

        let started = started_rx.recv_timeout(Duration::from_secs(30)).ok().flatten();
        let (mut seen, mut since) = (0.0, Instant::now());
        loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(result) => return result,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(card::stalled().into()),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            let fraction = started.as_ref().map_or(0.0, |p| p.0.fractionCompleted());
            if fraction != seen {
                (seen, since) = (fraction, Instant::now());
            }
            let go_on = progress(fraction as f32);
            if !go_on || since.elapsed() > Duration::from_secs(30) {
                if let Some(p) = &started {
                    p.0.cancel();
                }
                return Err(if go_on { card::stalled().into() } else { tr("stopped", "arrêté").into() });
            }
        }
    }
}

/// `NSProgress` peut être lu et annulé depuis n'importe quel fil.
struct Progress(Retained<NSProgress>);
// SAFETY : classe documentée comme sûre entre fils.
unsafe impl Send for Progress {}

/// Empêche macOS de mettre l'application en veille tant que la valeur existe.
pub fn keep_awake(reason: &str) -> impl Drop {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo};
    struct Awake(Retained<objc2::runtime::ProtocolObject<dyn NSObjectProtocol>>);
    impl Drop for Awake {
        fn drop(&mut self) {
            // SAFETY : l'activité rendue par `beginActivity…`.
            unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
        }
    }
    Awake(NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiated, &NSString::from_str(reason)))
}
