//! String catalog shared by the Anubis core and its UI.
//!
//! English is the source of truth (`locales/en.json`); French (`locales/fr.json`)
//! is a translation. A string missing from the active language falls back to
//! English, then to its key. The UI reads the very same JSON files.
//!
//! The language is English unless the user chose otherwise: see [`init`] and
//! [`preference`].
//!
//! Values may contain `{name}` placeholders, filled by [`t!`]. Format numbers
//! before passing them (e.g. `format!("{size:.1}")`): the catalog does not.

pub mod preference;

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// Raw catalogs, also served to the UI.
pub const EN_JSON: &str = include_str!("../locales/en.json");
pub const FR_JSON: &str = include_str!("../locales/fr.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    English,
    French,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::English, Language::French];

    /// ISO 639-1 code, also the name of the catalog file.
    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::French => "fr",
        }
    }

    /// Parses a language code or a locale such as `fr-FR`; anything else is `None`.
    pub fn from_code(code: &str) -> Option<Language> {
        let primary = code.split(['-', '_']).next()?.to_ascii_lowercase();
        Language::ALL.into_iter().find(|l| l.code() == primary)
    }

    /// The raw JSON catalog of this language, as the UI loads it.
    pub fn json(self) -> &'static str {
        match self {
            Language::English => EN_JSON,
            Language::French => FR_JSON,
        }
    }
}

static LANG: AtomicU8 = AtomicU8::new(0);

/// Sets the active language for every later lookup.
pub fn set_language(lang: Language) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

/// The active language (English unless changed).
pub fn language() -> Language {
    match LANG.load(Ordering::Relaxed) {
        1 => Language::French,
        _ => Language::English,
    }
}

/// Picks the language at start-up: `ANUBIS_LANG` if set to a known code, else
/// the user's saved choice, else English. The system locale is not used.
pub fn init() {
    let lang = std::env::var("ANUBIS_LANG")
        .ok()
        .and_then(|code| Language::from_code(&code))
        .or_else(preference::load);
    set_language(lang.unwrap_or_default());
}

type Catalog = HashMap<String, String>;

fn catalog(lang: Language) -> &'static Catalog {
    static CATALOGS: OnceLock<[Catalog; 2]> = OnceLock::new();
    let all = CATALOGS.get_or_init(|| {
        Language::ALL.map(|l| {
            serde_json::from_str(l.json())
                .unwrap_or_else(|e| panic!("locales/{}.json is not valid: {e}", l.code()))
        })
    });
    &all[lang as usize]
}

/// Looks `key` up in the active language, then in English, then returns the key itself.
pub fn t(key: &'static str) -> &'static str {
    lookup(language(), key)
}

fn lookup(lang: Language, key: &'static str) -> &'static str {
    catalog(lang)
        .get(key)
        .or_else(|| catalog(Language::English).get(key))
        .map_or(key, String::as_str)
}

/// Replaces each `{name}` placeholder of `template` with its value.
pub fn fill(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = template.to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), &value.to_string());
    }
    out
}

/// Translated string, with optional named placeholders:
/// `t!("legit.check.finished")`, `t!("legit.cli.report.failed", failed = n)`.
#[macro_export]
macro_rules! t {
    ($key:literal) => {
        $crate::t($key)
    };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::fill($crate::t($key), &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn placeholders(s: &str) -> BTreeSet<&str> {
        s.split('{')
            .skip(1)
            .filter_map(|p| p.split_once('}').map(|(name, _)| name))
            .collect()
    }

    #[test]
    fn catalogs_parse_and_english_is_complete() {
        for lang in Language::ALL {
            assert!(!catalog(lang).is_empty(), "{} is empty", lang.code());
        }
        for (key, value) in catalog(Language::English) {
            assert!(!value.trim().is_empty(), "en: empty value for {key}");
        }
    }

    #[test]
    fn translations_only_use_english_keys_and_placeholders() {
        let en = catalog(Language::English);
        for (key, value) in catalog(Language::French) {
            let reference = en
                .get(key)
                .unwrap_or_else(|| panic!("fr: unknown key {key}"));
            assert_eq!(
                placeholders(value),
                placeholders(reference),
                "fr: placeholders differ for {key}"
            );
        }
    }

    #[test]
    fn every_english_key_is_translated_to_french() {
        let fr = catalog(Language::French);
        let missing: Vec<_> = catalog(Language::English)
            .keys()
            .filter(|k| !fr.contains_key(*k))
            .collect();
        assert!(missing.is_empty(), "fr: missing translations {missing:?}");
    }

    #[test]
    fn lookup_falls_back_to_english_then_to_the_key() {
        assert_eq!(
            lookup(Language::French, "legit.check.finished"),
            "Analyse terminée !"
        );
        assert_eq!(
            lookup(Language::English, "legit.check.finished"),
            "Analysis complete!"
        );
        assert_eq!(lookup(Language::French, "no.such.key"), "no.such.key");
    }

    #[test]
    fn fill_replaces_named_placeholders() {
        let s = fill("{a} / {b} / {a}", &[("a", &1), ("b", &"x")]);
        assert_eq!(s, "1 / x / 1");
    }

    #[test]
    fn language_codes() {
        assert_eq!(Language::from_code("fr-FR"), Some(Language::French));
        assert_eq!(Language::from_code("en_US"), Some(Language::English));
        assert_eq!(Language::from_code("de"), None);
        assert_eq!(Language::default(), Language::English);
    }
}
