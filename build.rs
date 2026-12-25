//! For the web version: the data files src/files.rs reads, put in the program. Nothing for others.
use std::{env, fs, path::{Path, PathBuf}};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a != "wasm32") {
        return;
    }
    println!("cargo::rerun-if-changed=assets");
    let mut files = Vec::new();
    walk(Path::new("assets"), &mut files);
    files.sort();
    let mut out = String::from("pub const FILES: &[(&str, Option<&str>)] = &[\n");
    for f in &files {
        let name = f.to_str().unwrap();
        let read = name.ends_with(".luau") || name.starts_with("assets/defs/") || ["assets/map.ron", "assets/newyork.ron"].contains(&name);
        let text = if read { format!("Some(include_str!({:?}))", fs::canonicalize(f).unwrap()) } else { "None".into() };
        out += &format!("({name:?}, {text}),\n");
    }
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("files.rs"), out + "];\n").unwrap();
}

fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { walk(&p, files) } else { files.push(p) }
    }
}
