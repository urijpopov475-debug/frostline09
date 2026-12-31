//! Language selection and offline catalogue. Keep stable IDs and saved text in
//! the source language, translate before measuring, wrapping or interpolating.
use std::{borrow::Cow, sync::atomic::{AtomicBool, Ordering}};
use crate::state::{storage_get, storage_set};

static RUSSIAN: AtomicBool = AtomicBool::new(true);
const KEY: &str = "frostline.lang";

#[cfg(target_arch = "wasm32")]
extern "C" {
    fn fl_is_ru() -> i32;
    fn fl_set_ru(ru: i32);
}

fn device_ru() -> bool {
    #[cfg(target_arch = "wasm32")]
    unsafe { fl_is_ru() != 0 }
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" { fn GetUserDefaultUILanguage() -> u16; }
        unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x19 }
    }
    #[cfg(not(any(target_os = "windows", target_arch = "wasm32")))]
    {
        ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|key|
            std::env::var(key).ok().filter(|s| !s.is_empty())
        ).is_some_and(|s| s.split(['_', '.', '-']).next() == Some("ru"))
    }
}

pub fn ru() -> bool { RUSSIAN.load(Ordering::Relaxed) }
pub fn init() {
    set(match storage_get(KEY).as_deref() {
        Some("ru") => true,
        Some("en") => false,
        _ => device_ru(),
    });
}

pub fn set(russian: bool) {
    RUSSIAN.store(russian, Ordering::Relaxed);
    storage_set(KEY, if russian { "ru" } else { "en" });
    #[cfg(target_arch = "wasm32")]
    unsafe { fl_set_ru(i32::from(russian)) }
}

pub fn tr(s: &str) -> Cow<'_, str> {
    if ru() || s.is_ascii() { return Cow::Borrowed(s); }
    Cow::Borrowed(english(s).or_else(|| crate::events::english(s)).unwrap_or(s))
}

pub fn distance(m: f32) -> String {
    let m = m.max(0.0);
    if m < 999.5 { format!("{m:.0} {}", tr("м")) }
    else { format!("{:.2} {}", m / 1000.0, tr("км")) }
}

// Both format strings are checked by the compiler, including named arguments.
macro_rules! loc {
    ($ru:literal, $en:literal $(, $arg:expr)* $(,)?) => {{
        if $crate::i18n::ru() { format!($ru $(, $arg)*) }
        else { format!($en $(, $arg)*) }
    }};
}
pub(crate) use loc;

mod en;
use en::english;
