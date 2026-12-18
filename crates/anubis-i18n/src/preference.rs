//! The user's language choice, kept across launches in a one-line file:
//! `<config dir>/anubis/language`, holding a language code such as `fr`.
//!
//! The config dir is `%APPDATA%` on Windows, `~/Library/Application Support`
//! on macOS and `$XDG_CONFIG_HOME` (or `~/.config`) elsewhere.

use crate::Language;
use std::io;
use std::path::{Path, PathBuf};

/// Where the choice is stored, if the config dir can be found.
pub fn path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("anubis").join("language"))
}

fn config_dir() -> Option<PathBuf> {
    let var = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library").join("Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
    }
}

/// The saved choice; `None` when nothing (valid) was saved.
pub fn load() -> Option<Language> {
    load_from(&path()?)
}

/// Saves the choice for the next launches.
pub fn save(lang: Language) -> io::Result<()> {
    let path = path().ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "no config directory for this user")
    })?;
    save_to(&path, lang)
}

fn load_from(path: &Path) -> Option<Language> {
    Language::from_code(std::fs::read_to_string(path).ok()?.trim())
}

fn save_to(path: &Path, lang: Language) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format!("{}\n", lang.code()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_choice_reads_back() {
        let dir = std::env::temp_dir().join(format!("anubis-i18n-test-{}", std::process::id()));
        let file = dir.join("anubis").join("language");
        assert_eq!(load_from(&file), None);
        for lang in Language::ALL {
            save_to(&file, lang).unwrap();
            assert_eq!(load_from(&file), Some(lang));
        }
        std::fs::write(&file, "klingon\n").unwrap();
        assert_eq!(load_from(&file), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn path_ends_in_the_anubis_folder() {
        if let Some(p) = path() {
            assert!(p.ends_with(Path::new("anubis").join("language")));
        }
    }
}
