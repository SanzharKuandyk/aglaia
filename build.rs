use std::{env, fs, path::PathBuf};

#[path = "src/config/brush_presets.rs"]
mod brush_presets;
#[path = "src/config/compile.rs"]
mod compile;
#[path = "src/config/settings.rs"]
mod settings;
#[path = "src/config/text.rs"]
mod text;

fn main() {
    const INPUT: &str = "config/desktop.txt";
    println!("cargo::rerun-if-changed={INPUT}");
    println!("cargo::rerun-if-changed=src/config/compile.rs");
    println!("cargo::rerun-if-changed=src/config/settings.rs");
    println!("cargo::rerun-if-changed=src/config/brush_presets.rs");
    println!("cargo::rerun-if-changed=src/config/text.rs");
    const BRUSHES: &str = "config/brushes.txt";
    println!("cargo::rerun-if-changed={BRUSHES}");
    const UI_TEXT: &str = "resources/en/ui.txt";
    println!("cargo::rerun-if-changed={UI_TEXT}");

    let text = fs::read_to_string(INPUT).unwrap_or_else(|error| panic!("{INPUT}: {error}"));
    let profile = compile::desktop(&text).unwrap_or_else(|error| panic!("{INPUT}: {error}"));
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    fs::write(output.join("desktop.rs"), profile).expect("write desktop profile");

    let text = fs::read_to_string(BRUSHES).unwrap_or_else(|error| panic!("{BRUSHES}: {error}"));
    let presets =
        brush_presets::compile(&text).unwrap_or_else(|error| panic!("{BRUSHES}: {error}"));
    fs::write(output.join("brushes.rs"), presets).expect("write brush presets");

    let ui_text = fs::read_to_string(UI_TEXT).unwrap_or_else(|error| panic!("{UI_TEXT}: {error}"));
    let compiled_text =
        text::compile(&ui_text).unwrap_or_else(|error| panic!("{UI_TEXT}: {error}"));
    fs::write(output.join("text.rs"), compiled_text).expect("write UI text catalog");
}
