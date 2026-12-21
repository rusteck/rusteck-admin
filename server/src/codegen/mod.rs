//! Code generator: turns a table definition into a plugin (entity, CRUD API, menu, page). The
//! result is ordinary source in `server/src/plugins/<name>/` and `web/src/pages/plugins/<name>/`,
//! written only when `CODEGEN_ROOT` points at a checkout (a development setting).

pub mod introspect;
pub mod package;
mod render;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// A development machine: a debug build with `RUSTECK_DEV=1` (or `true`). Anything else (a release
/// build, or no `RUSTECK_DEV`) counts as a deployment.
pub fn is_dev() -> bool {
    cfg!(debug_assertions) && std::env::var("RUSTECK_DEV").is_ok_and(|v| matches!(v.trim(), "1" | "true"))
}

/// The warning to show when the generator may write source files outside development: anyone with
/// the code-generator permission can then put code into the checkout at `root`, which the next
/// build runs. `None` when it can't write or this is a development machine.
pub fn write_warning(root: Option<&Path>) -> Option<String> {
    let root = root?;
    (!is_dev()).then(|| {
        format!(
            "CODEGEN_ROOT is set ({}) outside development: the code generator can write source files \
             there. Unset it on deployed servers (or set RUSTECK_DEV=1 on a debug build to mark a \
             development machine).",
            root.display()
        )
    })
}

pub use render::{
    EXTRA_DIR, EXTRA_PLACEHOLDERS, EXTRA_ROOTS, Extra, OVERRIDE_DIR, TEMPLATE_NAMES, Templates, builtin, placeholders,
    render, render_with,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    String,
    Text,
    Int,
    BigInt,
    Float,
    Bool,
    Date,
    DateTime,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct FieldSpec {
    /// snake_case column name.
    pub name: String,
    /// Label in the UI.
    pub title: String,
    pub kind: Kind,
    #[serde(default)]
    pub required: bool,
    /// Matched by the list's keyword search (text fields only).
    #[serde(default)]
    pub searchable: bool,
    /// Shown as a list column.
    #[serde(default = "yes")]
    pub in_list: bool,
    /// Dictionary code: edited with a select and shown as a tag (string fields only).
    #[serde(default)]
    pub dict: Option<String>,
    /// Gets its own filter above the list: a select for dictionaries, booleans and relations, a
    /// range for numbers and dates, "contains" for other text.
    #[serde(default)]
    pub filter: bool,
    /// Name of a generated plugin this field points at (integer fields): edited with a select of
    /// that plugin's records and shown by their label.
    #[serde(default)]
    pub relation: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IdKind {
    #[default]
    BigInt,
    Int,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct Spec {
    /// snake_case plugin name; also the module, URL segment and permission prefix.
    pub name: String,
    /// Menu and page title.
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_icon")]
    pub icon: String,
    /// Defaults to `plugin_<name>`. Set when generating code for an existing table.
    #[serde(default)]
    pub table: Option<String>,
    #[serde(default)]
    pub id_kind: IdKind,
    /// Adds `created_at` / `updated_at`, maintained by the API.
    #[serde(default = "yes")]
    pub timestamps: bool,
    pub fields: Vec<FieldSpec>,
    /// Keep the table in another database: an alias from `DATABASE_URL_<ALIAS>`.
    #[serde(default)]
    pub database: Option<String>,
    /// Adds `tenant_id`: each tenant sees only its own records (see `crate::tenant`).
    #[serde(default = "yes")]
    pub tenant: bool,
}

fn default_icon() -> String {
    "Box".into()
}

impl Spec {
    /// The other database the table lives in, if any.
    pub fn alias(&self) -> Option<&str> {
        self.database.as_deref().filter(|d| !d.is_empty())
    }

    pub fn table(&self) -> String {
        self.table.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| format!("plugin_{}", self.name))
    }

    pub fn validate(&self) -> Result<(), String> {
        if !is_ident(&self.name) || self.name.len() > 30 {
            return Err("name must be snake_case: a-z, 0-9 and _, starting with a letter, at most 30 characters".into());
        }
        if self.title.trim().is_empty() {
            return Err("title is required".into());
        }
        if !self.icon.chars().all(|c| c.is_ascii_alphanumeric()) || self.icon.is_empty() {
            return Err("icon must be a lucide icon name such as Box".into());
        }
        if !is_ident(&self.table()) {
            return Err("table must be snake_case".into());
        }
        if self.alias().is_some_and(|a| !is_ident(a)) {
            return Err("database must be an alias such as reports".into());
        }
        if self.fields.is_empty() {
            return Err("add at least one field".into());
        }
        if self.fields.len() > 50 {
            return Err("at most 50 fields".into());
        }
        let mut seen = std::collections::HashSet::new();
        for f in &self.fields {
            if !is_ident(&f.name) || f.name.len() > 40 {
                return Err(format!("field {:?}: name must be snake_case", f.name));
            }
            if RESERVED_FIELDS.contains(&f.name.as_str()) {
                return Err(format!("field {}: name is reserved", f.name));
            }
            if !seen.insert(f.name.as_str()) {
                return Err(format!("field {} is listed twice", f.name));
            }
            if f.title.trim().is_empty() {
                return Err(format!("field {}: title is required", f.name));
            }
            if f.searchable && !matches!(f.kind, Kind::String | Kind::Text) {
                return Err(format!("field {}: only text fields can be searched", f.name));
            }
            if f.filter && f.kind == Kind::Text {
                return Err(format!("field {}: long text cannot be a filter; make it searchable", f.name));
            }
            if let Some(target) = f.relation.as_deref().filter(|r| !r.is_empty()) {
                if !matches!(f.kind, Kind::Int | Kind::BigInt) {
                    return Err(format!("field {}: only integer fields can point at another plugin", f.name));
                }
                if !is_ident(target) {
                    return Err(format!("field {}: bad relation", f.name));
                }
            }
            if let Some(code) = f.dict.as_deref().filter(|c| !c.is_empty()) {
                if f.kind != Kind::String {
                    return Err(format!("field {}: only string fields can use a dictionary", f.name));
                }
                if !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.') {
                    return Err(format!("field {}: bad dictionary code", f.name));
                }
            }
        }
        Ok(())
    }

    /// The field records are labelled with in other plugins' selects: the first required text
    /// field, else the first text field.
    pub fn label_field(&self) -> Option<&FieldSpec> {
        let text = |f: &&FieldSpec| f.kind == Kind::String;
        self.fields.iter().filter(text).find(|f| f.required).or_else(|| self.fields.iter().find(text))
    }

    /// Plugins this one points at.
    pub fn relations(&self) -> impl Iterator<Item = &str> {
        self.fields.iter().filter_map(|f| f.relation.as_deref().filter(|r| !r.is_empty()))
    }
}

/// Names the entity or Rust already uses.
#[rustfmt::skip]
const RESERVED_FIELDS: &[&str] = &[
    "id", "created_at", "updated_at", "tenant_id", "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else",
    "enum", "extern", "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "unsafe", "use",
    "where", "while", "yield", "abstract", "become", "box", "do", "final", "macro", "override", "priv", "typeof",
    "unsized", "virtual",
];

/// `[a-z][a-z0-9_]*` without `__` or a trailing `_`, and not a Rust keyword.
pub fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && !s.contains("__")
        && !s.ends_with('_')
        && !RESERVED_FIELDS[4..].contains(&s)
}

pub fn pascal(snake: &str) -> String {
    snake
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect()
}

#[derive(Serialize, ToSchema)]
pub struct GeneratedFile {
    /// Relative to the repository root.
    pub path: String,
    pub content: String,
}

const MODS_MARKER: &str = "// codegen:mods";
const INSTALLED_MARKER: &str = "// codegen:installed";
const HEADER: &str = "//! Generated by rusteck codegen";

fn plugin_dir(root: &Path, name: &str) -> PathBuf {
    root.join("server/src/plugins").join(name)
}

fn page_dir(root: &Path, name: &str) -> PathBuf {
    root.join("web/src/pages/plugins").join(name)
}

/// Writes the files and registers the plugin. Refuses to overwrite anything.
pub fn write(root: &Path, spec: &Spec, files: &[GeneratedFile]) -> Result<(), String> {
    let registry = root.join("server/src/plugins/mod.rs");
    let source = std::fs::read_to_string(&registry).map_err(|e| format!("{}: {e}", registry.display()))?;
    if !source.contains(MODS_MARKER) || !source.contains(INSTALLED_MARKER) {
        return Err(format!("{} lacks the {MODS_MARKER} / {INSTALLED_MARKER} markers", registry.display()));
    }
    if source.contains(&format!("pub mod {};", spec.name)) {
        return Err(format!("plugin {} is already registered", spec.name));
    }
    for dir in [plugin_dir(root, &spec.name), page_dir(root, &spec.name)] {
        if dir.exists() {
            return Err(format!("{} already exists", dir.display()));
        }
    }
    for f in files {
        let path = root.join(&f.path);
        std::fs::create_dir_all(path.parent().expect("files live in a folder")).map_err(|e| e.to_string())?;
        std::fs::write(&path, &f.content).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let source = insert_before(&source, MODS_MARKER, &format!("pub mod {};", spec.name));
    let source =
        insert_before(&source, INSTALLED_MARKER, &format!("Arc::new({}::{}Plugin),", spec.name, pascal(&spec.name)));
    std::fs::write(&registry, source).map_err(|e| e.to_string())?;
    format_rust(
        root,
        &[registry, plugin_dir(root, &spec.name).join("mod.rs"), plugin_dir(root, &spec.name).join("entity.rs")],
    );
    Ok(())
}

/// Best effort: `rustfmt` with the server's config, when it is installed.
fn format_rust(root: &Path, files: &[PathBuf]) {
    let status = std::process::Command::new("rustfmt")
        .current_dir(root.join("server"))
        .args(["--edition", "2024"])
        .args(files)
        .status();
    if !status.is_ok_and(|s| s.success()) {
        tracing::warn!("rustfmt did not run on the generated plugin; run cargo fmt");
    }
}

/// Puts `line` on its own line above the marker, with the marker's indentation.
fn insert_before(source: &str, marker: &str, line: &str) -> String {
    let at = source.find(marker).expect("checked");
    let line_start = source[..at].rfind('\n').map_or(0, |i| i + 1);
    let indent = &source[line_start..at];
    format!("{}{indent}{line}\n{}", &source[..line_start], &source[line_start..])
}

/// Plugins the generator wrote (their `mod.rs` starts with its header) that are still on disk.
pub fn generated(root: &Path) -> Vec<String> {
    let Ok(dirs) = std::fs::read_dir(root.join("server/src/plugins")) else { return Vec::new() };
    let mut names: Vec<String> = dirs
        .flatten()
        .filter(|d| {
            std::fs::read_to_string(d.path().join("mod.rs")).is_ok_and(|s| s.starts_with(HEADER))
                || d.path().join(package::MANIFEST).exists()
        })
        .filter_map(|d| d.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

/// Deletes a generated plugin's source and unregisters it. Its table and menus stay.
/// The table a generated plugin's entity names, read from its source.
pub fn table_of(root: &Path, name: &str) -> Option<String> {
    let source = std::fs::read_to_string(plugin_dir(root, name).join("entity.rs")).ok()?;
    let rest = source.split("table_name = \"").nth(1)?;
    let table = rest.split('"').next()?;
    is_ident(table).then(|| table.to_owned())
}

pub fn remove(root: &Path, name: &str) -> Result<(), String> {
    if !is_ident(name) || !generated(root).iter().any(|n| n == name) {
        return Err(format!("{name} is not a generated plugin"));
    }
    let registry = root.join("server/src/plugins/mod.rs");
    let source = std::fs::read_to_string(&registry).map_err(|e| e.to_string())?;
    let mod_line = format!("pub mod {name};");
    let arc_line = format!("Arc::new({name}::{}Plugin),", pascal(name));
    let kept: Vec<&str> = source.lines().filter(|l| l.trim() != mod_line && l.trim() != arc_line).collect();
    std::fs::write(&registry, kept.join("\n") + "\n").map_err(|e| e.to_string())?;
    std::fs::remove_dir_all(plugin_dir(root, name)).map_err(|e| e.to_string())?;
    for dir in [page_dir(root, name), root.join("web/src/plugins").join(name)] {
        if dir.exists() {
            std::fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idents_and_markers() {
        assert!(is_ident("book_loan2"));
        for bad in ["", "Book", "2x", "a__b", "a_", "type", "a-b"] {
            assert!(!is_ident(bad), "{bad}");
        }
        assert_eq!(pascal("book_loan"), "BookLoan");
        let src = "pub mod notice;\n// codegen:mods\nfn f() {\n    vec![\n        x,\n        // codegen:installed\n    ]\n}\n";
        let out = insert_before(src, INSTALLED_MARKER, "y,");
        assert!(out.contains("        x,\n        y,\n        // codegen:installed"), "{out}");
    }
}
