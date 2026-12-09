//! Interface language. Game terms (affixes, slots, skills) stay in English,
//! like the game client the app reads; the app's own text follows [`current`].

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Pt,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Pt];

    /// Stable code, used to save the choice.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en-US",
            Lang::Pt => "pt-BR",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL
            .into_iter()
            .find(|l| l.code().eq_ignore_ascii_case(code))
    }

    /// The language's name in itself.
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Pt => "Português",
        }
    }
}

const EN: u8 = 0;
const PT: u8 = 1;

static LANG: AtomicU8 = AtomicU8::new(EN);

pub fn current() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        PT => Lang::Pt,
        _ => Lang::En,
    }
}

pub fn set(lang: Lang) {
    LANG.store(
        match lang {
            Lang::En => EN,
            Lang::Pt => PT,
        },
        Ordering::Relaxed,
    );
}

/// Picks the text for the current language.
pub fn t(en: &'static str, pt: &'static str) -> &'static str {
    match current() {
        Lang::En => en,
        Lang::Pt => pt,
    }
}

/// `tr!("English {x}", "Português {x}")`: `format!` in the current language.
#[macro_export]
macro_rules! tr {
    ($en:literal, $pt:literal $(,)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::En => format!($en),
            $crate::i18n::Lang::Pt => format!($pt),
        }
    };
    ($en:literal, $pt:literal, $($arg:tt)+) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::En => format!($en, $($arg)+),
            $crate::i18n::Lang::Pt => format!($pt, $($arg)+),
        }
    };
}

/// The operating system's language: Brazilian Portuguese if that is the
/// Windows display language, English for anything else.
pub fn system() -> Lang {
    from_locale(&system_locale())
}

fn from_locale(locale: &str) -> Lang {
    let locale = locale
        .split('.')
        .next()
        .unwrap_or_default()
        .replace('_', "-");
    if locale.eq_ignore_ascii_case("pt-BR") {
        Lang::Pt
    } else {
        Lang::En
    }
}

#[cfg(windows)]
fn system_locale() -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: no arguments, returns the user's display language id.
    match unsafe { GetUserDefaultUILanguage() } {
        0x0416 => "pt-BR".into(),
        _ => "en-US".into(),
    }
}

#[cfg(not(windows))]
fn system_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_brazilian_portuguese_is_portuguese() {
        assert_eq!(from_locale("pt-BR"), Lang::Pt);
        assert_eq!(from_locale("pt_BR.UTF-8"), Lang::Pt);
        assert_eq!(from_locale("pt-PT"), Lang::En);
        assert_eq!(from_locale("de-DE"), Lang::En);
        assert_eq!(from_locale(""), Lang::En);
    }

    #[test]
    fn codes_round_trip() {
        for lang in Lang::ALL {
            assert_eq!(Lang::from_code(lang.code()), Some(lang));
        }
    }
}
