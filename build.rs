use std::{env, fs, path::PathBuf};

#[path = "src/config/compile.rs"]
mod compile;
#[path = "src/config/settings.rs"]
mod settings;

fn main() {
    const INPUT: &str = "config/desktop.txt";
    println!("cargo::rerun-if-changed={INPUT}");
    println!("cargo::rerun-if-changed=src/config/compile.rs");
    println!("cargo::rerun-if-changed=src/config/settings.rs");

    let text = fs::read_to_string(INPUT).unwrap_or_else(|error| panic!("{INPUT}: {error}"));
    let profile = compile::desktop(&text).unwrap_or_else(|error| panic!("{INPUT}: {error}"));
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    fs::write(output.join("desktop.rs"), profile).expect("write desktop profile");
}
