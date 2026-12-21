use std::sync::{Arc, Mutex};

use anubis_helper::protocol::{ErrorCode, Request, Response};
use anubis_helper::{Helper, LaunchError};
use anubis_i18n::t;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HostInfo {
    os: String,
    os_version: String,
    arch: String,
    /// Raw block access needs root / Administrator.
    privileged: bool,
}

/// Every disk of the machine with its partitions, volumes and mount points,
/// serialized in camelCase for the UI (`sizeBytes`, `mountPoints`…).
#[tauri::command]
async fn list_drives() -> Vec<anubis_disk::Disk> {
    anubis_disk::list_disks()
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
    }
}

/// The privileged helper, started on first need and kept for the session.
#[derive(Default)]
struct HelperState(Arc<Mutex<Option<Helper>>>);

/// Checks raw access to a disk, starting the helper the first time (with
/// the system prompt). Fails with:
/// - `"denied"`: the user refused the prompt;
/// - `"disk_access"`: macOS refused raw access because Anubis lacks Full
///   Disk Access; the matching pane of System Settings is opened;
/// - `"failed"`: the helper could not start or the disk could not be
///   opened (the details go to the log).
#[tauri::command]
async fn probe_disk(path: String, state: tauri::State<'_, HelperState>) -> Result<(), String> {
    let slot = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut helper = slot.lock().unwrap_or_else(|e| e.into_inner());
        if helper.is_none() {
            *helper = Some(Helper::start(t!("helper.prompt")).map_err(|e| match e {
                LaunchError::Denied => "denied".to_string(),
                LaunchError::Failed(detail) => {
                    eprintln!("[anubis] helper failed to start: {detail}");
                    "failed".to_string()
                }
            })?);
        }
        let Some(running) = helper.as_mut() else {
            return Err("failed".to_string());
        };
        match running.request(&Request::Probe { path: path.clone() }) {
            Ok(Response::Probed { .. }) => Ok(()),
            Ok(Response::Error {
                code: ErrorCode::DiskAccess,
                ..
            }) => {
                // A helper started before the access is granted keeps the
                // refusal: the next attempt starts a new one.
                *helper = None;
                open_full_disk_access_settings();
                Err("disk_access".to_string())
            }
            Ok(other) => {
                eprintln!("[anubis] probe of {path}: {other:?}");
                Err("failed".to_string())
            }
            Err(e) => {
                // The helper is gone: the next attempt starts a new one.
                eprintln!("[anubis] helper lost: {e}");
                *helper = None;
                Err("failed".to_string())
            }
        }
    })
    .await
    .map_err(|e| {
        eprintln!("[anubis] probe task: {e}");
        "failed".to_string()
    })?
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
            probe_disk
        ])
        .run(tauri::generate_context!())
        .expect("error while running Anubis");
}

#[cfg(test)]
mod tests {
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
