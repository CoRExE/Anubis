use std::sync::{Arc, Mutex};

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

/// Makes sure raw disk access is available, showing the system prompt the
/// first time. Fails with `"denied"` when the user refuses, `"failed"` when
/// the prompt or the helper could not start (the details go to the log).
#[tauri::command]
async fn request_privileges(state: tauri::State<'_, HelperState>) -> Result<(), String> {
    let slot = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut helper = slot.lock().unwrap_or_else(|e| e.into_inner());
        if helper.is_some() {
            return Ok(());
        }
        match Helper::start(t!("helper.prompt")) {
            Ok(h) => {
                *helper = Some(h);
                Ok(())
            }
            Err(LaunchError::Denied) => Err("denied".to_string()),
            Err(LaunchError::Failed(detail)) => {
                eprintln!("[anubis] helper failed to start: {detail}");
                Err("failed".to_string())
            }
        }
    })
    .await
    .map_err(|e| {
        eprintln!("[anubis] helper launch task: {e}");
        "failed".to_string()
    })?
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
            request_privileges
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
