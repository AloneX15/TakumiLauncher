//! Language of the messages the backend shows to the player (errors, console lines).
//!
//! The interface chooses it (`set_language`) and it is stored in settings.json. Messages carry their
//! translations inline, so they are checked by the compiler and cost nothing at run time:
//!
//! ```ignore
//! bail!(t!("No se pudo leer el archivo.", "Couldn't read the file."));
//! sink.log(t!("Memoria: {size}", "Memory: {size}", size = format_gb(mb)));
//! ```
//!
//! Spanish first, English second; a new language adds one more literal to the macros.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Lang {
    Es = 0,
    En = 1,
}

static CURRENT: AtomicU8 = AtomicU8::new(Lang::Es as u8);

pub fn lang() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        _ => Lang::Es,
    }
}

/// "es", "en"; anything else falls back to Spanish.
pub fn set(code: Option<&str>) {
    let lang = match code {
        Some("en") => Lang::En,
        _ => Lang::Es,
    };
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn code(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "es",
        Lang::En => "en",
    }
}

/// A player-facing message in the current language. With extra arguments it formats like `format!`
/// (both texts must use the same placeholders; the compiler checks them).
#[macro_export]
macro_rules! t {
    ($es:literal, $en:literal $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::En => $en,
            $crate::i18n::Lang::Es => $es,
        }
    };
    ($es:literal, $en:literal, $($args:tt)+) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::En => format!($en, $($args)+),
            $crate::i18n::Lang::Es => format!($es, $($args)+),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_language() {
        set(Some("en"));
        assert_eq!(t!("Hola", "Hello"), "Hello");
        assert_eq!(t!("{n} mods", "{n} mods!", n = 3), "3 mods!");
        set(Some("xx"));
        assert_eq!(lang(), Lang::Es);
        assert_eq!(t!("Hola", "Hello"), "Hola");
        set(None);
    }
}
