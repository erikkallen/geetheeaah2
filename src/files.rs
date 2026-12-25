//! The game's own data files (defs, maps, mission scripts), by their path from the game's folder,
//! like `assets/defs/shops.json`. On disk; in a browser, which has no folders, build.rs puts them in
//! the program. Read data files through here, not with `std::fs`. (Textures and sounds: Bevy's
//! `AssetServer`, which fetches them in a browser.)

#[cfg(not(target_arch = "wasm32"))]
mod place {
    pub fn read(path: &str) -> std::io::Result<String> {
        std::fs::read_to_string(path)
    }

    pub fn names(dir: &str) -> std::io::Result<Vec<String>> {
        Ok(std::fs::read_dir(dir)?.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
    }

    pub fn exists(path: &str) -> bool {
        std::path::Path::new(path).exists()
    }
}

#[cfg(target_arch = "wasm32")]
mod place {
    use std::io::{Error, ErrorKind};

    // FILES: every file under assets/, sorted by path; the text of those the game reads itself
    include!(concat!(env!("OUT_DIR"), "/files.rs"));

    pub fn read(path: &str) -> std::io::Result<String> {
        let at = FILES.binary_search_by_key(&path, |f| f.0).map_err(|_| Error::from(ErrorKind::NotFound))?;
        FILES[at].1.map(String::from).ok_or_else(|| Error::other("not in the web version (build.rs)"))
    }

    pub fn names(dir: &str) -> std::io::Result<Vec<String>> {
        let names: Vec<String> = FILES.iter().filter_map(|f| f.0.strip_prefix(dir)?.strip_prefix('/')).filter(|n| !n.contains('/')).map(String::from).collect();
        if names.is_empty() { Err(ErrorKind::NotFound.into()) } else { Ok(names) }
    }

    pub fn exists(path: &str) -> bool {
        FILES.iter().any(|f| f.0.strip_prefix(path).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
    }
}

pub use place::{exists, read};

/// The names of what's in `dir`, sorted.
pub fn list(dir: &str) -> std::io::Result<Vec<String>> {
    let mut names = place::names(dir)?;
    names.sort();
    Ok(names)
}
