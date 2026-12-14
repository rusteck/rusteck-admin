//! Local file storage for uploads, served at [`PUBLIC_PREFIX`].

use std::path::{Component, Path, PathBuf};

/// Where uploaded files are served from.
pub const PUBLIC_PREFIX: &str = "/uploads";

#[derive(Clone, Debug)]
pub struct Storage {
    /// Directory files are written to.
    pub dir: PathBuf,
    /// Largest accepted file, in bytes.
    pub max_bytes: usize,
}

impl Default for Storage {
    fn default() -> Self {
        Self { dir: PathBuf::from("uploads"), max_bytes: 10 * 1024 * 1024 }
    }
}

/// The library group a file extension belongs to, or `None` when it may not be uploaded.
///
/// Files are served from the app's own origin, so anything a browser would run (HTML, SVG,
/// scripts) is refused.
pub fn kind_of(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "ico" => "image",
        "pdf" | "txt" | "md" | "csv" | "json" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" => {
            "document"
        }
        "mp4" | "webm" | "mov" => "video",
        "mp3" | "wav" | "ogg" | "m4a" => "audio",
        "zip" | "gz" | "tgz" | "7z" | "rar" => "archive",
        _ => return None,
    })
}

/// Lower-case extension of a client-supplied file name.
pub fn extension(name: &str) -> String {
    Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase()
}

/// A client-supplied file name reduced to its last component, for display only.
pub fn display_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    let base: String = base.chars().filter(|c| !c.is_control()).take(200).collect();
    if base.is_empty() { "file".into() } else { base }
}

impl Storage {
    /// Absolute location of a stored relative path; `None` if it would leave the directory.
    pub fn resolve(&self, relative: &str) -> Option<PathBuf> {
        let path = Path::new(relative);
        path.components().all(|c| matches!(c, Component::Normal(_))).then(|| self.dir.join(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_active_content_and_escapes() {
        assert_eq!(kind_of("png"), Some("image"));
        assert_eq!(kind_of("svg"), None);
        assert_eq!(kind_of("html"), None);
        assert_eq!(display_name("../../etc/passwd"), "passwd");
        assert_eq!(display_name("C:\\a\\b.png"), "b.png");
        let s = Storage::default();
        assert!(s.resolve("2026/12/a.png").is_some());
        assert!(s.resolve("../a.png").is_none());
        assert!(s.resolve("/etc/passwd").is_none());
    }
}
