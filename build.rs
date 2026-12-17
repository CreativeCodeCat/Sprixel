//! Embeds the bundled palettes (`data/palettes/*.gpl`) in the program, so a lone executable
//! (the portable Windows build) still has them when no palette folder sits beside it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=data/palettes");
    let dir = Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets this")).join("data/palettes");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "gpl"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();

    let mut out = String::from("pub const EMBEDDED_PALETTES: &[(&str, &str)] = &[\n");
    for file in &files {
        println!("cargo:rerun-if-changed={}", file.display());
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        writeln!(out, "    ({name:?}, include_str!({:?})),", file.display().to_string()).expect("writing to a String");
    }
    out.push_str("];\n");
    let target = Path::new(&std::env::var("OUT_DIR").expect("cargo sets this")).join("embedded_palettes.rs");
    std::fs::write(target, out).expect("writing the embedded palette list");
}
