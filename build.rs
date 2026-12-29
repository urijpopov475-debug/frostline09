//! Совместимость wasm-сборки с современным rustc.
//!
//! `quad-storage-sys` и `sapp-jsutils` объявляют JS-импорты без атрибута
//! `#[link(wasm_import_module = "env")]`. Новый rust-lld по умолчанию считает
//! такие символы неразрешёнными, поэтому для wasm32 разрешаем линкеру
//! превращать их в импорты из модуля `env` — именно туда их кладут
//! `mq_js_bundle.js` (sapp_jsutils) и `quad-storage.js`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if arch == "wasm32" {
        println!("cargo:rustc-link-arg=--allow-undefined");
    }
}
