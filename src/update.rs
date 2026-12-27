//! Mise à jour depuis l'application : la dernière version publiée sur GitHub
//! est téléchargée, vérifiée, puis mise à la place de l'application.

use crate::lang::tr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/AGAGNEPAIN/x-raw-lab/releases/latest";
const DOWNLOADS: &str = "https://github.com/AGAGNEPAIN/x-raw-lab/releases/download/";
const PAGE: &str = "https://github.com/AGAGNEPAIN/x-raw-lab/releases/latest";
const IDENTIFIER: &str = "app.x-raw-lab";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    url: String,
    sha256: String,
}

#[derive(Clone, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Installing,
    /// La nouvelle version est en place : il reste à redémarrer.
    Installed,
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    state: Arc<Mutex<State>>,
    /// La fenêtre de mise à jour est affichée.
    pub open: bool,
}

impl Updater {
    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    /// Cherche une version plus récente. `quiet` : au lancement, sans fenêtre,
    /// et une panne de réseau ne dit rien.
    pub fn check(&mut self, ctx: &egui::Context, quiet: bool) {
        self.open |= !quiet;
        {
            let mut state = self.state.lock().unwrap();
            if matches!(*state, State::Checking | State::Installing | State::Installed) {
                return;
            }
            *state = State::Checking;
        }
        self.run(ctx, move || match latest() {
            Ok(r) if newer(&r.version, CURRENT) => State::Available(r),
            Ok(_) => State::UpToDate,
            Err(_) if quiet => State::Idle,
            Err(e) => State::Failed(e),
        });
    }

    pub fn install(&mut self, ctx: &egui::Context, release: Release) {
        let Some(app) = bundle() else { return };
        *self.state.lock().unwrap() = State::Installing;
        self.run(ctx, move || match install(&release, &app) {
            Ok(()) => State::Installed,
            Err(e) => State::Failed(e),
        });
    }

    fn run(&self, ctx: &egui::Context, work: impl FnOnce() -> State + Send + 'static) {
        let (state, ctx) = (self.state.clone(), ctx.clone());
        std::thread::spawn(move || {
            let next = work();
            *state.lock().unwrap() = next;
            ctx.request_repaint();
        });
    }
}

/// Vrai si l'application tourne depuis un « .app », même en lecture seule.
pub fn packaged() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.ancestors().any(|p| p.extension().is_some_and(|e| e == "app")))
}

/// L'application en cours, si elle tourne depuis un « .app » que l'on peut
/// remplacer (pas depuis la copie en lecture seule que macOS crée pour une
/// application jamais déplacée).
pub fn bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let app = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))?;
    (!app.to_string_lossy().contains("/AppTranslocation/")).then(|| app.to_path_buf())
}

/// Ouvre l'application à nouveau dès que celle-ci s'est arrêtée.
pub fn reopen_after_exit() {
    let Some(app) = bundle() else { return };
    let _ = Command::new("/bin/sh")
        .args(["-c", "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; /usr/bin/open \"$0\""])
        .arg(app)
        .arg(std::process::id().to_string())
        .spawn();
}

pub fn open_page() {
    let _ = Command::new("/usr/bin/open").arg(PAGE).spawn();
}

fn output(command: &mut Command) -> Result<String, String> {
    let out = command.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn curl() -> Command {
    let mut c = Command::new("/usr/bin/curl");
    c.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "15", "--max-time", "600", "-A", "x-raw-lab"]);
    c
}

fn latest() -> Result<Release, String> {
    let json = output(curl().arg(LATEST)).map_err(|e| tf!("Can't reach GitHub: {e}", "GitHub est injoignable : {e}"))?;
    parse(&json)
}

fn parse(json: &str) -> Result<Release, String> {
    let bad = || tr("The latest release can't be read", "La dernière version publiée est illisible").to_string();
    let value: serde_json::Value = serde_json::from_str(json).map_err(|_| bad())?;
    let version = value["tag_name"].as_str().ok_or_else(bad)?.trim_start_matches('v').to_string();
    let asset = value["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with("-arm64.zip"))))
        .ok_or_else(bad)?;
    let url = asset["browser_download_url"].as_str().filter(|u| u.starts_with(DOWNLOADS)).ok_or_else(bad)?;
    let sha256 = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).ok_or_else(bad)?;
    Ok(Release { version, url: url.to_string(), sha256: sha256.to_string() })
}

/// « 0.10.0 » est plus récent que « 0.9.1 ».
fn newer(candidate: &str, current: &str) -> bool {
    let numbers = |v: &str| v.split('.').map(|n| n.parse().unwrap_or(0)).collect::<Vec<u32>>();
    numbers(candidate) > numbers(current)
}

/// Remplace `app` par la version publiée. L'ancienne reste en place tant que
/// la nouvelle n'est pas téléchargée et vérifiée.
fn install(release: &Release, app: &Path) -> Result<(), String> {
    // À côté de l'application : le remplacement reste sur le même disque.
    let work = app.with_file_name(format!(".x-raw-lab-update-{}", std::process::id()));
    std::fs::create_dir(&work).map_err(|e| tf!("Can't write next to the app: {e}", "Impossible d'écrire à côté de l'application : {e}"))?;
    let result = replace(release, app, &work);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn replace(release: &Release, app: &Path, work: &Path) -> Result<(), String> {
    let zip = work.join("update.zip");
    output(curl().arg("-o").arg(&zip).arg(&release.url)).map_err(|e| tf!("Download failed: {e}", "Le téléchargement a échoué : {e}"))?;
    let sum = output(Command::new("/usr/bin/shasum").args(["-a", "256"]).arg(&zip))?;
    if sum.split_whitespace().next() != Some(release.sha256.as_str()) {
        return Err(tr("The downloaded file is damaged", "Le fichier téléchargé est abîmé").into());
    }
    swap(&zip, release, app, work)
}

/// Décompresse l'archive, vérifie l'application qu'elle contient et la met à la
/// place de l'ancienne, qui part dans le dossier de travail.
fn swap(zip: &Path, release: &Release, app: &Path, work: &Path) -> Result<(), String> {
    let unpacked = work.join("unpacked");
    output(Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(zip).arg(&unpacked))?;
    let new = std::fs::read_dir(&unpacked)
        .map_err(|e| e.to_string())?
        .filter_map(|e| Some(e.ok()?.path()))
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .ok_or_else(|| tr("No app in the download", "Aucune application dans le téléchargement").to_string())?;
    let plist = |key: &str| output(Command::new("/usr/bin/plutil").args(["-extract", key, "raw", "-o", "-"]).arg(new.join("Contents/Info.plist")));
    let signed = output(Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(&new)).is_ok();
    if !signed || plist("CFBundleIdentifier")?.trim() != IDENTIFIER || plist("CFBundleShortVersionString")?.trim() != release.version {
        return Err(tr("The downloaded app is not the expected one", "L'application téléchargée n'est pas celle attendue").into());
    }
    let old = work.join("previous.app");
    std::fs::rename(app, &old).map_err(|e| tf!("Can't replace the app: {e}", "Impossible de remplacer l'application : {e}"))?;
    if let Err(e) = std::fs::rename(&new, app) {
        let _ = std::fs::rename(&old, app);
        return Err(tf!("Can't replace the app: {e}", "Impossible de remplacer l'application : {e}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(newer("0.10.0", "0.9.1") && newer("1.0.0", "0.9.9"));
        assert!(!newer("0.4.0", "0.4.0") && !newer("0.3.9", "0.4.0"));
    }

    #[test]
    fn only_a_checksummed_release_of_this_project_is_accepted() {
        let release = |url: &str, digest: &str| {
            format!(r#"{{"tag_name":"v9.0.0","assets":[{{"name":"X-Raw-Lab-9.0.0-arm64.zip","browser_download_url":"{url}","digest":{digest}}}]}}"#)
        };
        let good = format!("{DOWNLOADS}v9.0.0/X-Raw-Lab-9.0.0-arm64.zip");
        assert_eq!(parse(&release(&good, "\"sha256:ab\"")).unwrap().version, "9.0.0");
        assert!(parse(&release(&good, "null")).is_err());
        assert!(parse(&release("https://example.com/a-arm64.zip", "\"sha256:ab\"")).is_err());
    }

    /// À lancer après `packaging/build-app.sh` : l'archive construite doit
    /// remplacer une application factice.
    #[test]
    #[ignore]
    fn the_packaged_app_replaces_an_app() {
        let folder = std::env::temp_dir().join(format!("xrawlab-update-{}", std::process::id()));
        let (app, work) = (folder.join("X Raw Lab.app"), folder.join("work"));
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        let zip = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("dist/X-Raw-Lab-{CURRENT}-arm64.zip"));
        let release = |version: &str| Release { version: version.into(), url: String::new(), sha256: String::new() };
        // Une autre version que celle annoncée : rien n'est remplacé.
        assert!(swap(&zip, &release("9.9.9"), &app, &work).is_err());
        assert!(!app.join("Contents/MacOS").exists());
        std::fs::remove_dir_all(&work).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        swap(&zip, &release(CURRENT), &app, &work).unwrap();
        assert!(app.join("Contents/MacOS/x-raw-lab").is_file());
        assert!(work.join("previous.app").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
