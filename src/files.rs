//! The game's own data files (defs, maps, mission scripts), by their path from the game's folder,
//! like `assets/defs/shops.json`. On disk; in a browser, which has no folders, build.rs puts them in
//! the program. Read data files through here, not with `std::fs`. (Textures and sounds: Bevy's
//! `AssetServer`, which fetches them in a browser.)
//!
//! And what the game keeps for the player (saves, settings): `keep`, `kept` and `kept_since`, in files,
//! or in the browser's local storage.

#[cfg(not(target_arch = "wasm32"))]
mod place {
    use std::path::Path;
    use web_time::SystemTime;

    pub fn read(path: &str) -> std::io::Result<String> {
        std::fs::read_to_string(path)
    }

    pub fn names(dir: &str) -> std::io::Result<Vec<String>> {
        Ok(std::fs::read_dir(dir)?.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
    }

    pub fn exists(path: &str) -> bool {
        std::path::Path::new(path).exists()
    }

    /// Writes `text` next to the old file and then puts it in its place, so a crash halfway keeps the old.
    pub fn keep(file: &Path, text: &str) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let new = file.with_extension("json.new");
        std::fs::write(&new, text)?;
        std::fs::rename(new, file)
    }

    pub fn kept(file: &Path) -> std::io::Result<String> {
        std::fs::read_to_string(file)
    }

    /// When it was written; `None`: there is no such file.
    pub fn kept_since(file: &Path) -> Option<SystemTime> {
        let about = std::fs::metadata(file).ok()?;
        Some(about.modified().unwrap_or(SystemTime::UNIX_EPOCH))
    }
}

#[cfg(target_arch = "wasm32")]
mod place {
    use std::io::{Error, ErrorKind};
    use std::path::Path;
    use web_time::{Duration, SystemTime};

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

    /// `Err` too when the browser's settings forbid it.
    fn storage() -> std::io::Result<web_sys::Storage> {
        web_sys::window().and_then(|w| w.local_storage().ok().flatten()).ok_or_else(|| Error::other("the browser keeps nothing for this page"))
    }

    /// The milliseconds since 1970 and the text, a line each: local storage has no file times.
    fn entry(file: &Path) -> std::io::Result<(u64, String)> {
        let entry = storage()?.get_item(&file.to_string_lossy()).ok().flatten().ok_or(ErrorKind::NotFound)?;
        let (at, text) = entry.split_once('\n').ok_or(ErrorKind::InvalidData)?;
        Ok((at.parse().unwrap_or(0), text.into()))
    }

    pub fn keep(file: &Path, text: &str) -> std::io::Result<()> {
        let at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
        storage()?.set_item(&file.to_string_lossy(), &format!("{at}\n{text}")).map_err(|_| Error::other("the browser's storage is full"))
    }

    pub fn kept(file: &Path) -> std::io::Result<String> {
        entry(file).map(|e| e.1)
    }

    pub fn kept_since(file: &Path) -> Option<SystemTime> {
        match entry(file) {
            Ok((at, _)) => Some(SystemTime::UNIX_EPOCH + Duration::from_millis(at)),
            // there, but not ours to read: a broken save, not an empty slot
            Err(e) => (e.kind() == ErrorKind::InvalidData).then_some(SystemTime::UNIX_EPOCH),
        }
    }
}

pub use place::{exists, keep, kept, kept_since, read};

/// The names of what's in `dir`, sorted.
pub fn list(dir: &str) -> std::io::Result<Vec<String>> {
    let mut names = place::names(dir)?;
    names.sort();
    Ok(names)
}
