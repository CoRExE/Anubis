use serde::Serialize;

/// A physical drive as the UI sees it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Drive {
    /// Short identifier: disk2, sda, C:...
    id: String,
    path: String,
    model: String,
    size_bytes: u64,
    removable: bool,
    /// Hosts the OS or Anubis itself: full wipe is forbidden.
    system: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HostInfo {
    os: String,
    os_version: String,
    arch: String,
    /// Raw block access needs root / Administrator.
    privileged: bool,
}

fn short_id(path: &str) -> String {
    path.trim_start_matches("\\\\.\\")
        .trim_start_matches("/dev/r")
        .trim_start_matches("/dev/")
        .to_string()
}

#[tauri::command]
async fn list_drives() -> Vec<Drive> {
    anubis_legit::drives::list_physical_drives()
        .into_iter()
        .map(|d| Drive {
            id: short_id(&d.path),
            path: d.path,
            model: d.model,
            size_bytes: d.size_bytes,
            removable: d.removable,
            system: d.system,
        })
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

pub fn run() {
    anubis_i18n::init_from_system();
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_drives,
            host_info,
            i18n_catalog
        ])
        .run(tauri::generate_context!())
        .expect("error while running Anubis");
}
