//! Plugin packages: a zip of a plugin's source, to move it between checkouts.
//!
//! A package holds `plugin.json` (`{"name", "version", "description"}`) and the plugin's folders,
//! at the same paths as in the repository:
//!
//! - `server/src/plugins/<name>/` (required; its `mod.rs` defines `<Pascal>Plugin`)
//! - `web/src/pages/plugins/<name>/` (its pages)
//! - `web/src/plugins/<name>/` (its UI slots)
//!
//! Importing writes those folders into the checkout and registers the plugin, like the code
//! generator does; it takes effect when the server is rebuilt. Nothing is overwritten.

use std::{
    io::{Cursor, Read, Write},
    path::{Component, Path},
};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{INSTALLED_MARKER, MODS_MARKER, insert_before, is_ident, page_dir, pascal, plugin_dir};

pub const MANIFEST: &str = "plugin.json";
/// Largest package and largest unpacked total accepted.
pub const MAX_PACKAGE: usize = 20 * 1024 * 1024;
const MAX_UNPACKED: u64 = 100 * 1024 * 1024;
const MAX_FILES: usize = 2000;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
}

fn slot_dir(root: &Path, name: &str) -> std::path::PathBuf {
    root.join("web/src/plugins").join(name)
}

/// The folders a plugin's package carries, relative to the repository root.
fn folders(name: &str) -> [String; 3] {
    [
        format!("server/src/plugins/{name}/"),
        format!("web/src/pages/plugins/{name}/"),
        format!("web/src/plugins/{name}/"),
    ]
}

/// Zips a plugin in `root`. `manifest` describes it (the running server knows its version).
pub fn pack(root: &Path, manifest: &Manifest) -> Result<Vec<u8>, String> {
    let name = &manifest.name;
    if !is_ident(name) || !plugin_dir(root, name).join("mod.rs").exists() {
        return Err(format!("no plugin source for {name} in this checkout"));
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file(MANIFEST, options).map_err(|e| e.to_string())?;
    zip.write_all(serde_json::to_string_pretty(manifest).expect("serializes").as_bytes()).map_err(|e| e.to_string())?;
    for folder in folders(name) {
        let dir = root.join(&folder);
        if !dir.exists() {
            continue;
        }
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            let mut entries: Vec<_> = std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let path = e.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let rel = path.strip_prefix(root).map_err(|e| e.to_string())?;
                let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
                zip.start_file(rel, options).map_err(|e| e.to_string())?;
                zip.write_all(&std::fs::read(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

/// Reads and checks a package without writing anything: its manifest and files.
/// A package's files: path inside the checkout → contents.
pub type Files = Vec<(String, Vec<u8>)>;

pub fn read(bytes: &[u8]) -> Result<(Manifest, Files), String> {
    if bytes.len() > MAX_PACKAGE {
        return Err(format!("a package is at most {} MB", MAX_PACKAGE / 1024 / 1024));
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not a zip file: {e}"))?;
    if zip.len() > MAX_FILES {
        return Err(format!("a package holds at most {MAX_FILES} files"));
    }
    let mut manifest: Option<Manifest> = None;
    let mut files = Vec::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let raw = entry.name().map_err(|e| e.to_string())?.into_owned();
        let safe = !raw.starts_with('/')
            && !raw.contains('\\')
            && Path::new(&raw).components().all(|c| matches!(c, Component::Normal(_)));
        if !safe || entry.is_symlink() {
            return Err(format!("{raw}: unsafe path in the package"));
        }
        total += entry.size();
        if total > MAX_UNPACKED {
            return Err("the package unpacks to more than 100 MB".into());
        }
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut data).map_err(|e| format!("{raw}: {e}"))?;
        if raw == MANIFEST {
            manifest = Some(serde_json::from_slice(&data).map_err(|e| format!("{MANIFEST}: {e}"))?);
        } else {
            files.push((raw, data));
        }
    }
    let manifest = manifest.ok_or_else(|| format!("the package has no {MANIFEST}"))?;
    let name = &manifest.name;
    if !is_ident(name) {
        return Err(format!("{name:?} is not a valid plugin name (snake_case)"));
    }
    let allowed = folders(name);
    if let Some((path, _)) = files.iter().find(|(p, _)| !allowed.iter().any(|a| p.starts_with(a.as_str()))) {
        return Err(format!("{path} is outside the plugin's folders ({})", allowed.join(", ")));
    }
    let module = format!("server/src/plugins/{name}/mod.rs");
    let source = files.iter().find(|(p, _)| *p == module).map(|(_, d)| String::from_utf8_lossy(d).into_owned());
    let plugin_struct = format!("struct {}Plugin", pascal(name));
    if !source.is_some_and(|s| s.contains(&plugin_struct)) {
        return Err(format!("{module} must define pub {plugin_struct}"));
    }
    Ok((manifest, files))
}

/// Unpacks a package into `root` and registers the plugin. Returns its manifest.
pub fn install(root: &Path, bytes: &[u8]) -> Result<Manifest, String> {
    let (manifest, files) = read(bytes)?;
    let name = &manifest.name;
    let registry = root.join("server/src/plugins/mod.rs");
    let source = std::fs::read_to_string(&registry).map_err(|e| format!("{}: {e}", registry.display()))?;
    if !source.contains(MODS_MARKER) || !source.contains(INSTALLED_MARKER) {
        return Err(format!("{} lacks the {MODS_MARKER} / {INSTALLED_MARKER} markers", registry.display()));
    }
    if source.contains(&format!("pub mod {name};")) {
        return Err(format!("plugin {name} is already registered"));
    }
    for dir in [plugin_dir(root, name), page_dir(root, name), slot_dir(root, name)] {
        if dir.exists() {
            return Err(format!("{} already exists", dir.display()));
        }
    }
    for (path, data) in &files {
        let target = root.join(path);
        std::fs::create_dir_all(target.parent().expect("files live in a folder")).map_err(|e| e.to_string())?;
        std::fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    // Kept with the source: marks it as installed from a package (so it can be removed here).
    std::fs::write(plugin_dir(root, name).join(MANIFEST), serde_json::to_string_pretty(&manifest).expect("serializes"))
        .map_err(|e| e.to_string())?;
    let source = insert_before(&source, MODS_MARKER, &format!("pub mod {name};"));
    let source = insert_before(&source, INSTALLED_MARKER, &format!("Arc::new({name}::{}Plugin),", pascal(name)));
    std::fs::write(&registry, source).map_err(|e| e.to_string())?;
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (path, body) in files {
            zip.start_file(*path, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn packages_stay_inside_their_folders() {
        let manifest = (MANIFEST, r#"{"name": "shop"}"#);
        let module = ("server/src/plugins/shop/mod.rs", "pub struct ShopPlugin;");
        assert!(read(&zip_of(&[manifest, module, ("web/src/pages/plugins/shop/index.tsx", "x")])).is_ok());
        for bad in [
            vec![manifest, module, ("server/src/lib.rs", "x")],
            vec![manifest, module, ("server/src/plugins/shop/../../lib.rs", "x")],
            vec![manifest, module, ("web/src/pages/plugins/other/index.tsx", "x")],
            vec![manifest, ("server/src/plugins/shop/mod.rs", "no struct")],
            vec![(MANIFEST, r#"{"name": "../x"}"#)],
            vec![module],
        ] {
            assert!(read(&zip_of(&bad)).is_err(), "{bad:?}");
        }
        assert!(read(b"not a zip").is_err());
    }
}
