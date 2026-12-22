use std::sync::{Arc, Mutex};

use anubis_disk::Disk;
use anubis_helper::protocol::{ErrorCode, Request, Response};
use anubis_helper::{Helper, LaunchError};
use anubis_i18n::t;
use anubis_legit::checker::{CheckEvent, Report};
use serde::Serialize;
use tauri::ipc::Channel;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HostInfo {
    os: String,
    os_version: String,
    arch: String,
    /// Raw block access needs root / Administrator.
    privileged: bool,
    /// Started with `--demo`: the UI shows simulated disks.
    demo: bool,
}

/// Starts the interface on simulated disks, for UI development. The choice
/// holds for the whole run: real and simulated disks are never mixed.
const DEMO_FLAG: &str = "--demo";

fn demo_mode() -> bool {
    std::env::args().skip(1).any(|a| a == DEMO_FLAG)
}

/// A disk with what the UI shows first: the names the user knows, the main
/// filesystem and the space measured on the mounted volumes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiskView {
    names: Vec<String>,
    filesystem: Option<String>,
    /// Size of the partitions whose free space is known.
    measured_bytes: Option<u64>,
    free_bytes: Option<u64>,
    #[serde(flatten)]
    disk: Disk,
}

impl From<Disk> for DiskView {
    fn from(disk: Disk) -> Self {
        let space = disk.measured_space();
        Self {
            names: disk.volume_names().into_iter().map(String::from).collect(),
            filesystem: disk.main_filesystem().map(String::from),
            measured_bytes: space.map(|(size, _)| size),
            free_bytes: space.map(|(_, free)| free),
            disk,
        }
    }
}

/// Every disk of the machine with its partitions, volumes and mount points,
/// serialized in camelCase for the UI (`sizeBytes`, `mountPoints`…). Empty in
/// demo mode.
#[tauri::command]
async fn list_drives() -> Vec<DiskView> {
    if demo_mode() {
        return Vec::new();
    }
    anubis_disk::list_disks()
        .into_iter()
        .map(DiskView::from)
        .collect()
}

#[tauri::command]
fn host_info() -> HostInfo {
    let os_version = if cfg!(target_os = "macos") {
        std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    } else {
        String::new()
    };
    #[cfg(unix)]
    let privileged = unsafe { libc::geteuid() } == 0;
    #[cfg(not(unix))]
    let privileged = false;

    HostInfo {
        os: std::env::consts::OS.to_string(),
        os_version,
        arch: std::env::consts::ARCH.to_string(),
        privileged,
        demo: demo_mode(),
    }
}

/// The privileged helper, started on first need and kept for the session.
#[derive(Default)]
struct HelperState(Arc<Mutex<Option<Helper>>>);

/// Why a disk could not be reached; the UI has a message for each.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
enum DiskError {
    /// The user refused the system prompt.
    Denied,
    /// macOS refused raw access because Anubis lacks Full Disk Access; the
    /// matching pane of System Settings is opened.
    DiskAccess,
    /// A volume of the disk is in use: nothing was written.
    Busy { volume: String },
    /// Anything else; the details go to the log.
    Failed,
}

/// Sends a request to the helper, starting it the first time (with the
/// system prompt). `on_event` receives the progress of a check. Demo mode
/// never reaches a disk: every request fails.
async fn ask_helper(
    state: &HelperState,
    request: Request,
    on_event: impl FnMut(CheckEvent) + Send + 'static,
) -> Result<Response, DiskError> {
    if demo_mode() {
        eprintln!("[anubis] raw access is off in demo mode");
        return Err(DiskError::Failed);
    }
    let slot = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut helper = slot.lock().unwrap_or_else(|e| e.into_inner());
        if helper.is_none() {
            *helper = Some(Helper::start(t!("helper.prompt")).map_err(|e| match e {
                LaunchError::Denied => DiskError::Denied,
                LaunchError::Failed(detail) => {
                    eprintln!("[anubis] helper failed to start: {detail}");
                    DiskError::Failed
                }
            })?);
        }
        let Some(running) = helper.as_mut() else {
            return Err(DiskError::Failed);
        };
        match running.request_with_progress(&request, on_event) {
            Ok(Response::Error {
                code,
                detail,
                volume,
            }) => {
                eprintln!("[anubis] {request:?}: {detail}");
                Err(match code {
                    ErrorCode::DiskAccess => {
                        // A helper started before the access is granted keeps the
                        // refusal: the next attempt starts a new one.
                        *helper = None;
                        open_full_disk_access_settings();
                        DiskError::DiskAccess
                    }
                    ErrorCode::Busy => DiskError::Busy {
                        volume: volume.unwrap_or_default(),
                    },
                    _ => DiskError::Failed,
                })
            }
            Ok(response) => Ok(response),
            Err(e) => {
                // The helper is gone: the next attempt starts a new one.
                eprintln!("[anubis] helper lost: {e}");
                *helper = None;
                Err(DiskError::Failed)
            }
        }
    })
    .await
    .unwrap_or_else(|e| {
        eprintln!("[anubis] helper task: {e}");
        Err(DiskError::Failed)
    })
}

/// Checks raw access to a disk, without writing anything.
#[tauri::command]
async fn probe_disk(path: String, state: tauri::State<'_, HelperState>) -> Result<(), DiskError> {
    ask_helper(&state, Request::Probe { path }, |_| {})
        .await
        .map(|_| ())
}

/// Runs the authenticity check on `points` checkpoints, with its progress on
/// `on_event`. The original data is back in place when it returns.
#[tauri::command]
async fn check_disk(
    path: String,
    points: u32,
    on_event: Channel<CheckEvent>,
    state: tauri::State<'_, HelperState>,
) -> Result<Report, DiskError> {
    let forward = move |event| {
        // A closed window must not stop the check.
        let _ = on_event.send(event);
    };
    match ask_helper(&state, Request::Check { path, points }, forward).await? {
        Response::Checked { report } => Ok(report),
        other => {
            eprintln!("[anubis] unexpected answer to a check: {other:?}");
            Err(DiskError::Failed)
        }
    }
}

/// Opens Privacy & Security ▸ Full Disk Access in System Settings.
fn open_full_disk_access_settings() {
    #[cfg(target_os = "macos")]
    if let Err(e) = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
        .spawn()
    {
        eprintln!("[anubis] cannot open System Settings: {e}");
    }
}

/// The UI's strings: the active language's catalog and the English one it falls back to.
#[derive(Serialize)]
struct Catalog {
    lang: &'static str,
    strings: &'static str,
    fallback: &'static str,
}

#[tauri::command]
fn i18n_catalog() -> Catalog {
    let lang = anubis_i18n::language();
    Catalog {
        lang: lang.code(),
        strings: lang.json(),
        fallback: anubis_i18n::Language::English.json(),
    }
}

/// The result of a language switch.
#[derive(Serialize)]
struct Switched {
    catalog: Catalog,
    /// False when the choice could not be saved: it then lasts this session only.
    saved: bool,
}

/// Switches the language now and saves the choice for the next launches.
#[tauri::command]
fn set_language(code: String) -> Result<Switched, String> {
    let lang = anubis_i18n::Language::from_code(&code)
        .ok_or_else(|| format!("unknown language: {code}"))?;
    anubis_i18n::set_language(lang);
    let saved = anubis_i18n::preference::save(lang)
        .inspect_err(|e| eprintln!("[anubis] language not saved: {e}"))
        .is_ok();
    Ok(Switched {
        catalog: i18n_catalog(),
        saved,
    })
}

pub fn run() {
    anubis_i18n::init();
    tauri::Builder::default()
        .manage(HelperState::default())
        .invoke_handler(tauri::generate_handler![
            list_drives,
            host_info,
            i18n_catalog,
            set_language,
            probe_disk,
            check_disk
        ])
        .run(tauri::generate_context!())
        .expect("error while running Anubis");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashMap};

    const UI: &str = include_str!("../../ui/index.html");

    /// Every quoted `'ui.…'` literal in the UI script.
    fn ui_literals() -> BTreeSet<&'static str> {
        UI.match_indices("'ui.")
            .filter_map(|(i, _)| {
                let rest = &UI[i + 1..];
                let key = &rest[..rest.find('\'')?];
                key.chars()
                    .all(|c| c.is_ascii_lowercase() || "._".contains(c))
                    .then_some(key)
            })
            .collect()
    }

    fn english() -> HashMap<String, String> {
        serde_json::from_str(anubis_i18n::Language::English.json()).unwrap()
    }

    /// The UI picks its message from the code.
    #[test]
    fn disk_errors_carry_a_code() {
        let busy = DiskError::Busy {
            volume: "/Volumes/KEY".into(),
        };
        assert_eq!(
            serde_json::to_string(&busy).unwrap(),
            r#"{"code":"busy","volume":"/Volumes/KEY"}"#
        );
        assert_eq!(
            serde_json::to_string(&DiskError::DiskAccess).unwrap(),
            r#"{"code":"disk_access"}"#
        );
    }

    /// The field names are the UI's contract.
    #[test]
    fn a_disk_view_adds_to_the_disk_what_the_ui_shows_first() {
        let disk = Disk {
            id: "disk4".into(),
            path: "/dev/rdisk4".into(),
            model: "DISK".into(),
            size_bytes: 128,
            bus: anubis_disk::Bus::Usb,
            removable: true,
            system: false,
            partitions: vec![anubis_disk::Partition {
                size_bytes: 120,
                filesystem: Some("exfat".into()),
                label: Some("Mon Disque".into()),
                free_bytes: Some(100),
                ..Default::default()
            }],
        };
        let json = serde_json::to_value(DiskView::from(disk)).unwrap();
        assert_eq!(json["names"], serde_json::json!(["Mon Disque"]));
        assert_eq!(json["filesystem"], "exfat");
        assert_eq!(json["measuredBytes"], 120);
        assert_eq!(json["freeBytes"], 100);
        assert_eq!(json["id"], "disk4");
        assert_eq!(json["sizeBytes"], 128);
    }

    #[test]
    fn every_ui_string_is_in_the_catalog() {
        let en = english();
        // A TN() key names a plural pair: key.one and key.other.
        let has = |k: &str| {
            en.contains_key(k)
                || (en.contains_key(&format!("{k}.one")) && en.contains_key(&format!("{k}.other")))
        };
        let missing: Vec<_> = ui_literals().into_iter().filter(|k| !has(k)).collect();
        assert!(
            missing.is_empty(),
            "missing from locales/en.json: {missing:?}"
        );
    }

    #[test]
    fn every_ui_catalog_string_is_used() {
        let used = ui_literals();
        let unused: Vec<_> = english()
            .into_keys()
            .filter(|k| k.starts_with("ui."))
            .filter(|k| {
                let plural_base = k.strip_suffix(".one").or_else(|| k.strip_suffix(".other"));
                !used.contains(k.as_str()) && !plural_base.is_some_and(|b| used.contains(b))
            })
            .collect();
        assert!(unused.is_empty(), "unused UI strings: {unused:?}");
    }
}
