use std::{env, fs, path::PathBuf};

#[path = "src/text_catalog.rs"]
mod text_catalog;

fn main() {
    const UI_TEXT: &str = "resources/en/ui.txt";
    println!("cargo::rerun-if-changed={UI_TEXT}");
    println!("cargo::rerun-if-changed=src/text_catalog.rs");

    let ui_text = fs::read_to_string(UI_TEXT).unwrap_or_else(|error| panic!("{UI_TEXT}: {error}"));
    let compiled_text =
        text_catalog::compile(&ui_text).unwrap_or_else(|error| panic!("{UI_TEXT}: {error}"));
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    fs::write(output.join("text.rs"), compiled_text).expect("write UI text catalog");
}
