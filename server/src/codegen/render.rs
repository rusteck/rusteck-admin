//! Fills the templates in `templates/`. Each `__PLACEHOLDER__` is replaced once per file; user
//! text goes in as escaped string literals only.

use std::fmt::Write;

use super::{FieldSpec, GeneratedFile, IdKind, Kind, Spec, pascal};

const ENTITY: &str = include_str!("templates/entity.rs.tpl");
const MODULE: &str = include_str!("templates/mod.rs.tpl");
const DTO: &str = include_str!("templates/dto.rs.tpl");
const SERVICE: &str = include_str!("templates/service.rs.tpl");
const API: &str = include_str!("templates/api.rs.tpl");
const PAGE: &str = include_str!("templates/page.tsx.tpl");

/// A Rust string literal.
fn rs(s: &str) -> String {
    format!("{s:?}")
}

/// A JS string literal.
fn js(s: &str) -> String {
    serde_json::to_string(s).expect("strings serialize")
}

/// The files the generator fills, by name. A checkout can override each one.
pub const TEMPLATE_NAMES: [&str; 6] =
    ["api.rs.tpl", "dto.rs.tpl", "entity.rs.tpl", "mod.rs.tpl", "page.tsx.tpl", "service.rs.tpl"];

/// Where a checkout keeps its overrides, relative to `CODEGEN_ROOT`.
pub const OVERRIDE_DIR: &str = "server/codegen-templates";

/// The built-in text of a template.
pub fn builtin(name: &str) -> Option<&'static str> {
    match name {
        "api.rs.tpl" => Some(API),
        "dto.rs.tpl" => Some(DTO),
        "entity.rs.tpl" => Some(ENTITY),
        "mod.rs.tpl" => Some(MODULE),
        "page.tsx.tpl" => Some(PAGE),
        "service.rs.tpl" => Some(SERVICE),
        _ => None,
    }
}

/// Every `__PLACEHOLDER__` in a template, in order of first use.
pub fn placeholders(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("__") {
        let after = &rest[at + 2..];
        // `__NAME__`: capitals and single underscores, then a closing `__`.
        let run = after.len() - after.trim_start_matches(|c: char| c.is_ascii_uppercase() || c == '_').len();
        let candidate = &after[..run];
        match candidate.strip_suffix("__") {
            Some(name) if name.starts_with(|c: char| c.is_ascii_uppercase()) && !name.contains("__") => {
                let token = format!("__{name}__");
                if !out.contains(&token) {
                    out.push(token);
                }
                rest = &after[run..];
            }
            _ => rest = after,
        }
    }
    out
}

/// Extra templates: `<OVERRIDE_DIR>/extra/<id>.tpl`, each producing one more file.
pub const EXTRA_DIR: &str = "extra";

/// The line an extra template starts with: `@target <path>`, the file it produces.
const TARGET: &str = "@target ";

/// Placeholders an extra template (and its target path) may use.
pub const EXTRA_PLACEHOLDERS: [&str; 9] = [
    "__NAME__",
    "__PASCAL__",
    "__TABLE__",
    "__TITLE__",
    "__TITLE_JS__",
    "__ICON__",
    "__DESCRIPTION__",
    "__FIELD_NAMES__",
    "__FIELDS_JSON__",
];

/// Where an extra file may go: inside the feature's own folders, so removing it removes the file.
pub const EXTRA_ROOTS: [&str; 2] = ["server/src/plugins/__NAME__/", "web/src/pages/plugins/__NAME__/"];

/// A template for one more generated file.
#[derive(Clone, Debug, serde::Serialize, utoipa::ToSchema)]
pub struct Extra {
    /// File name without `.tpl`: letters, digits, `-` and `_`.
    pub id: String,
    /// Path of the file it produces, relative to the repository root; placeholders allowed.
    pub target: String,
    pub content: String,
}

impl Extra {
    pub fn valid_id(id: &str) -> bool {
        !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    }

    /// Why `target` can't be used, if it can't.
    pub fn check_target(target: &str) -> Result<(), String> {
        let inside = EXTRA_ROOTS.iter().any(|r| target.starts_with(r) && target.len() > r.len());
        let clean = target.split('/').all(|c| !c.is_empty() && c != "." && c != "..") && !target.contains('\\');
        if !inside || !clean {
            return Err(format!("the target must be a file under {}", EXTRA_ROOTS.join(" or ")));
        }
        if [
            "server/src/plugins/__NAME__/api.rs",
            "server/src/plugins/__NAME__/dto.rs",
            "server/src/plugins/__NAME__/entity.rs",
            "server/src/plugins/__NAME__/mod.rs",
            "server/src/plugins/__NAME__/service.rs",
            "web/src/pages/plugins/__NAME__/index.tsx",
        ]
        .contains(&target)
        {
            return Err(format!("{target} is generated from a built-in template; override that one instead"));
        }
        Ok(())
    }

    /// `@target` line, then the body.
    pub fn to_file(&self) -> String {
        format!("{TARGET}{}\n{}", self.target, self.content)
    }

    pub fn parse(id: &str, file: &str) -> Option<Self> {
        let (first, content) = file.split_once('\n').unwrap_or((file, ""));
        let target = first.trim().strip_prefix(TARGET.trim())?.trim().to_owned();
        Some(Self { id: id.to_owned(), target, content: content.to_owned() })
    }

    /// The checkout's extra templates, sorted by id; unreadable or malformed ones are skipped.
    pub fn load_all(root: &std::path::Path) -> Vec<Self> {
        let Ok(entries) = std::fs::read_dir(root.join(OVERRIDE_DIR).join(EXTRA_DIR)) else { return Vec::new() };
        let mut out: Vec<Self> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let id = name.strip_suffix(".tpl").filter(|id| Self::valid_id(id))?;
                let extra = Self::parse(id, &std::fs::read_to_string(e.path()).ok()?)?;
                Self::check_target(&extra.target).ok().map(|_| extra)
            })
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }
}

/// The templates a render uses.
pub struct Templates {
    pub api: String,
    pub dto: String,
    pub entity: String,
    pub module: String,
    pub page: String,
    pub service: String,
    pub extras: Vec<Extra>,
}

impl Templates {
    pub fn builtin() -> Self {
        Self {
            api: API.into(),
            dto: DTO.into(),
            entity: ENTITY.into(),
            module: MODULE.into(),
            page: PAGE.into(),
            service: SERVICE.into(),
            extras: Vec::new(),
        }
    }

    /// The built-ins with any override found in `root`'s [`OVERRIDE_DIR`], plus its extras.
    pub fn load(root: Option<&std::path::Path>) -> Self {
        let read = |name: &str| {
            root.and_then(|r| std::fs::read_to_string(r.join(OVERRIDE_DIR).join(name)).ok())
                .unwrap_or_else(|| builtin(name).expect("known template").to_owned())
        };
        Self {
            api: read("api.rs.tpl"),
            dto: read("dto.rs.tpl"),
            entity: read("entity.rs.tpl"),
            module: read("mod.rs.tpl"),
            page: read("page.tsx.tpl"),
            service: read("service.rs.tpl"),
            extras: root.map(Extra::load_all).unwrap_or_default(),
        }
    }
}

/// Fills an extra template and its target path.
fn render_extra(spec: &Spec, extra: &Extra) -> GeneratedFile {
    let pairs = [
        ("__NAME__", spec.name.clone()),
        ("__PASCAL__", pascal(&spec.name)),
        ("__TABLE__", spec.table()),
        ("__TITLE__", spec.title.trim().to_owned()),
        ("__TITLE_JS__", js(spec.title.trim())),
        ("__ICON__", spec.icon.clone()),
        ("__DESCRIPTION__", spec.description.trim().to_owned()),
        ("__FIELD_NAMES__", spec.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ")),
        ("__FIELDS_JSON__", serde_json::to_string_pretty(&spec.fields).expect("fields serialize")),
    ];
    let mut path = extra.target.clone();
    let mut content = extra.content.clone();
    for (key, value) in &pairs {
        // Names are snake_case, so the path stays inside the feature's folders.
        if matches!(*key, "__NAME__" | "__PASCAL__" | "__TABLE__") {
            path = path.replace(key, value);
        }
        content = content.replace(key, value);
    }
    GeneratedFile { path, content }
}

fn fill(template: &str, pairs: &[(&str, String)]) -> String {
    // A custom template may leave a placeholder out; the built-ins use them all.
    let builtin = [API, DTO, ENTITY, MODULE, PAGE, SERVICE].contains(&template);
    let mut out = template.to_owned();
    for (key, value) in pairs {
        debug_assert!(!builtin || out.contains(key), "{key} missing");
        out = out.replace(key, value);
    }
    out
}

fn rust_type(k: Kind) -> &'static str {
    match k {
        Kind::String | Kind::Text => "String",
        Kind::Int => "i32",
        Kind::BigInt => "i64",
        Kind::Float => "f64",
        Kind::Bool => "bool",
        Kind::Date => "chrono::NaiveDate",
        Kind::DateTime => "chrono::DateTime<chrono::FixedOffset>",
    }
}

/// Booleans are never optional: unset means false.
fn optional(f: &FieldSpec) -> bool {
    !f.required && f.kind != Kind::Bool
}

fn field_type(f: &FieldSpec) -> String {
    if optional(f) { format!("Option<{}>", rust_type(f.kind)) } else { rust_type(f.kind).into() }
}

fn is_text(f: &FieldSpec) -> bool {
    matches!(f.kind, Kind::String | Kind::Text)
}

fn dict(f: &FieldSpec) -> Option<&str> {
    f.dict.as_deref().filter(|d| !d.is_empty())
}

fn relation(f: &FieldSpec) -> Option<&str> {
    f.relation.as_deref().filter(|r| !r.is_empty())
}

/// How a field filters the list.
#[derive(PartialEq)]
enum FilterKind {
    /// One value from a select: dictionaries, booleans, relations.
    Exact,
    /// Text that contains the value.
    Contains,
    /// `<name>_from` / `<name>_to`: numbers and dates.
    Range,
}

fn filter_kind(f: &FieldSpec) -> Option<FilterKind> {
    if !f.filter {
        return None;
    }
    Some(match f.kind {
        _ if dict(f).is_some() || relation(f).is_some() => FilterKind::Exact,
        Kind::Bool => FilterKind::Exact,
        Kind::String | Kind::Text => FilterKind::Contains,
        _ => FilterKind::Range,
    })
}

/// The Rust type a filter parameter is read as.
fn filter_type(f: &FieldSpec) -> &'static str {
    match f.kind {
        Kind::String | Kind::Text => "String",
        Kind::Int | Kind::BigInt if relation(f).is_some() => "i64",
        k => rust_type(k),
    }
}

/// A record's field as a spreadsheet cell (`r` is the record).
fn export_cell(f: &FieldSpec) -> String {
    let n = &f.name;
    let opt = optional(f);
    match f.kind {
        Kind::String | Kind::Text => format!("r.{n}.into()"),
        Kind::Bool => format!("if r.{n} {{ \"yes\" }} else {{ \"no\" }}.into()"),
        Kind::Int | Kind::BigInt | Kind::Float if opt => format!("r.{n}.map_or_else(|| \"\".into(), Cell::from)"),
        Kind::Int | Kind::BigInt | Kind::Float => format!("r.{n}.into()"),
        Kind::Date if opt => format!("r.{n}.map(|d| d.to_string()).into()"),
        Kind::Date => format!("r.{n}.to_string().into()"),
        Kind::DateTime if opt => format!("r.{n}.map(|d| d.format(\"%Y-%m-%d %H:%M:%S\").to_string()).into()"),
        Kind::DateTime => format!("r.{n}.format(\"%Y-%m-%d %H:%M:%S\").to_string().into()"),
    }
}

/// The value to store for a request field.
fn set_value(f: &FieldSpec) -> String {
    match (is_text(f), optional(f)) {
        (true, true) => format!("crate::api::users::non_empty(req.{})", f.name),
        (true, false) => format!("req.{}.trim().to_owned()", f.name),
        _ => format!("req.{}", f.name),
    }
}

/// The files for a spec, from the built-in templates.
pub fn render(spec: &Spec) -> Vec<GeneratedFile> {
    render_with(spec, &Templates::builtin())
}

/// The files for a spec, from `t`.
pub fn render_with(spec: &Spec, t: &Templates) -> Vec<GeneratedFile> {
    let name = &spec.name;
    let pascal = pascal(name);
    let id = match spec.id_kind {
        IdKind::BigInt => "i64",
        IdKind::Int => "i32",
    };

    // --- entity.rs
    let mut entity_fields = String::new();
    for f in &spec.fields {
        if f.kind == Kind::Text {
            entity_fields.push_str("    #[sea_orm(column_type = \"Text\")]\n");
        }
        writeln!(entity_fields, "    pub {}: {},", f.name, field_type(f)).unwrap();
    }
    if spec.tenant {
        entity_fields.push_str("    #[sea_orm(default_value = 0, indexed)]\n    pub tenant_id: i64,\n");
    }
    if spec.timestamps {
        entity_fields.push_str("    pub created_at: chrono::DateTime<chrono::FixedOffset>,\n");
        entity_fields.push_str("    pub updated_at: chrono::DateTime<chrono::FixedOffset>,\n");
    }
    let has_float = spec.fields.iter().any(|f| f.kind == Kind::Float);
    let entity = fill(
        &t.entity,
        &[
            ("__EQ__", if has_float { String::new() } else { " Eq,".into() }),
            ("__TABLE__", spec.table()),
            ("__PASCAL__", pascal.clone()),
            ("__ID__", id.into()),
            ("__ENTITY_FIELDS__", entity_fields),
        ],
    );

    // --- mod.rs
    let mut req_fields = String::new();
    let mut validate = String::new();
    let mut create_sets = String::new();
    let mut update_sets = String::new();
    for f in &spec.fields {
        if f.kind == Kind::Bool {
            req_fields.push_str("    #[serde(default)]\n");
        }
        writeln!(req_fields, "    pub {}: {},", f.name, field_type(f)).unwrap();
        if f.required && is_text(f) {
            writeln!(
                validate,
                "        if self.{}.trim().is_empty() {{\n            return Err(AppError::bad_request({}));\n        }}",
                f.name,
                rs(&format!("{} is required", f.title.trim()))
            )
            .unwrap();
        }
        writeln!(create_sets, "        {}: Set({}),", f.name, set_value(f)).unwrap();
        writeln!(update_sets, "    am.{} = Set({});", f.name, set_value(f)).unwrap();
    }
    if spec.timestamps {
        create_sets.push_str("        created_at: Set(now.into()),\n        updated_at: Set(now.into()),\n");
        update_sets.push_str("    am.updated_at = Set(chrono::Utc::now().into());\n");
    }
    let searchable: Vec<&FieldSpec> = spec.fields.iter().filter(|f| f.searchable).collect();
    let search = if searchable.is_empty() {
        String::new()
    } else {
        let conds: String =
            searchable.iter().map(|f| format!(".add(Column::{}.like(&kw))", pascal_field(&f.name))).collect();
        format!(
            "    if let Some(kw) = q.keyword() {{\n        query = query.filter(Condition::any(){conds});\n    }}\n"
        )
    };
    let mut filter_fields = String::new();
    let mut filters = String::new();
    for f in &spec.fields {
        let Some(kind) = filter_kind(f) else { continue };
        let (n, col, ty) = (&f.name, pascal_field(&f.name), filter_type(f));
        match kind {
            FilterKind::Exact | FilterKind::Contains => {
                writeln!(filter_fields, "    pub {n}: Option<{ty}>,").unwrap();
                let (get, op) = if ty == "String" {
                    (
                        format!("f.{n}.as_deref().filter(|v| !v.is_empty())"),
                        if kind == FilterKind::Exact { "eq" } else { "contains" },
                    )
                } else {
                    (format!("f.{n}"), "eq")
                };
                writeln!(
                    filters,
                    "    if let Some(v) = {get} {{\n        query = query.filter(Column::{col}.{op}(v));\n    }}"
                )
                .unwrap();
            }
            FilterKind::Range => {
                writeln!(filter_fields, "    pub {n}_from: Option<{ty}>,\n    pub {n}_to: Option<{ty}>,").unwrap();
                writeln!(
                    filters,
                    "    if let Some(v) = f.{n}_from {{\n        query = query.filter(Column::{col}.gte(v));\n    }}"
                )
                .unwrap();
                writeln!(
                    filters,
                    "    if let Some(v) = f.{n}_to {{\n        query = query.filter(Column::{col}.lte(v));\n    }}"
                )
                .unwrap();
            }
        }
    }
    let mut export_cells: String =
        spec.fields.iter().map(|f| format!("                {},\n", export_cell(f))).collect();
    let mut export_headers: Vec<String> = spec.fields.iter().map(|f| rs(f.title.trim())).collect();
    if spec.timestamps {
        export_cells.push_str("                r.created_at.format(\"%Y-%m-%d %H:%M:%S\").to_string().into(),\n");
        export_headers.push(rs("Created"));
    }
    let label = match spec.label_field() {
        Some(f) if f.required => format!("r.{}", f.name),
        Some(f) => format!("r.{}.filter(|s| !s.is_empty()).unwrap_or_else(|| format!(\"#{{}}\", r.id))", f.name),
        None => "format!(\"#{}\", r.id)".into(),
    };
    let description = if spec.description.trim().is_empty() { spec.title.trim() } else { spec.description.trim() };
    let title_doc = spec.title.trim().replace(['\n', '\r'], " ");
    let db_expr = match spec.alias() {
        Some(alias) => format!("state.db_for({})", rs(alias)),
        None => "&state.db".into(),
    };
    let database_fn = match spec.alias() {
        Some(alias) => format!(
            "\n    fn database(&self) -> Option<&'static str> {{\n        Some({})\n    }}\n",
            rs(alias)
        ),
        None => String::new(),
    };
    let tenant_migrate = if spec.tenant {
        format!("        super::add_tenant_column(db, \"{}\").await?;\n", spec.table())
    } else {
        String::new()
    };
    let query_mut = if searchable.is_empty() && filters.is_empty() && !spec.tenant {
        "let ".into()
    } else {
        "let mut ".into()
    };
    let tenant_filter = if spec.tenant {
        "    if let Some(t) = tenant_scope {\n        query = query.filter(Column::TenantId.eq(t));\n    }\n".into()
    } else {
        "    let _ = tenant_scope;\n".into()
    };
    let tenant_set = if spec.tenant {
        "        tenant_id: Set(tenant::for_new(current, None)),\n".into()
    } else {
        String::new()
    };
    let tenant_check = if spec.tenant {
        "    tenant::ensure_own(current, found.tenant_id, \"record\")?;\n".into()
    } else {
        String::new()
    };
    let tenant_delete = if spec.tenant {
        "    let doomed = match tenant::scope(current) {\n        Some(t) => doomed.filter(Column::TenantId.eq(t)),\n        None => doomed,\n    };\n".into()
    } else {
        String::new()
    };
    let current = if spec.tenant { "current".into() } else { "_current".into() };
    let id_into = if spec.id_kind == IdKind::Int { ".into()".into() } else { String::new() };

    let module = fill(
        &t.module,
        &[
            ("__TITLE_DOC__", title_doc.clone()),
            ("__PASCAL__", pascal.clone()),
            ("__TITLE__", rs(spec.title.trim())),
            ("__ICON__", rs(&spec.icon)),
            ("__DESCRIPTION__", rs(description)),
            ("__TENANT_MIGRATE__", tenant_migrate),
            ("__NAME__", name.clone()),
            ("__DATABASE_FN__", database_fn),
        ],
    );
    let dto = fill(
        &t.dto,
        &[
            ("__PASCAL__", pascal.clone()),
            ("__REQ_FIELDS__", req_fields),
            ("__VALIDATE__", validate),
            ("__FILTER_FIELDS__", filter_fields),
        ],
    );
    let service = fill(
        &t.service,
        &[
            ("__TITLE_DOC__", title_doc.clone()),
            ("__CONDITION__", if searchable.is_empty() { String::new() } else { "Condition, ".into() }),
            ("__QUERY_MUT__", query_mut),
            ("__Q__", if searchable.is_empty() { "_q".into() } else { "q".into() }),
            ("__F__", if filters.is_empty() { "_f".into() } else { "f".into() }),
            ("__TENANT_FILTER__", tenant_filter),
            ("__SEARCH__", search),
            ("__FILTERS__", filters),
            ("__NOW__", if spec.timestamps { "    let now = chrono::Utc::now();\n".into() } else { String::new() }),
            ("__CREATE_SETS__", create_sets),
            ("__TENANT_SET__", tenant_set),
            ("__TENANT_CHECK__", tenant_check),
            ("__UPDATE_SETS__", update_sets),
            ("__TENANT_DELETE__", tenant_delete),
            ("__EXPORT_CELLS__", export_cells),
            ("__EXPORT_HEADERS__", export_headers.join(", ")),
            ("__LABEL__", label),
            ("__CURRENT__", current),
            ("__ID__", id.into()),
            ("__ID_INTO__", id_into),
            ("__NAME__", name.clone()),
            ("__DB__", db_expr),
        ],
    );
    let api = fill(
        &t.api,
        &[("__TITLE_DOC__", title_doc), ("__NAME__", name.clone()), ("__ID__", id.into())],
    );

    let mut files = vec![
        GeneratedFile { path: format!("server/src/plugins/{name}/mod.rs"), content: module },
        GeneratedFile { path: format!("server/src/plugins/{name}/api.rs"), content: api },
        GeneratedFile { path: format!("server/src/plugins/{name}/dto.rs"), content: dto },
        GeneratedFile { path: format!("server/src/plugins/{name}/service.rs"), content: service },
        GeneratedFile { path: format!("server/src/plugins/{name}/entity.rs"), content: entity },
        GeneratedFile {
            path: format!("web/src/pages/plugins/{name}/index.tsx"),
            content: page(spec, &pascal, &t.page),
        },
    ];
    for extra in &t.extras {
        let file = render_extra(spec, extra);
        // Two extras aimed at one file: the first (by id) wins.
        if !files.iter().any(|f| f.path == file.path) {
            files.push(file);
        }
    }
    files
}

/// SeaORM's `Column` variant for a field.
fn pascal_field(name: &str) -> String {
    pascal(name)
}

fn ts_type(f: &FieldSpec) -> &'static str {
    match f.kind {
        Kind::String | Kind::Text | Kind::Date | Kind::DateTime => "string",
        Kind::Int | Kind::BigInt | Kind::Float => "number",
        Kind::Bool => "boolean",
    }
}

fn is_number(f: &FieldSpec) -> bool {
    matches!(f.kind, Kind::Int | Kind::BigInt | Kind::Float)
}

fn page(spec: &Spec, pascal: &str, template: &str) -> String {
    let fields = &spec.fields;
    let any = |p: &dyn Fn(&FieldSpec) -> bool| fields.iter().any(p);
    let has_dict_form = any(&|f| dict(f).is_some());
    let has_dict_list = any(&|f| dict(f).is_some() && f.in_list);
    let has_bool = any(&|f| f.kind == Kind::Bool);
    let has_bool_list = any(&|f| f.kind == Kind::Bool && f.in_list);
    let has_input =
        any(&|f| f.kind != Kind::Bool && f.kind != Kind::Text && dict(f).is_none() && relation(f).is_none());
    let has_text = any(&|f| f.kind == Kind::Text);
    let has_datetime = any(&|f| f.kind == Kind::DateTime);
    let searchable = any(&|f| f.searchable);

    let mut icons = vec!["Download", "Pencil", "Plus", "Trash2"];
    if has_bool_list {
        icons.extend(["Check", "Minus"]);
    }
    icons.sort_unstable();
    let mut imports = String::new();
    let filtered: Vec<(&FieldSpec, FilterKind)> =
        fields.iter().filter_map(|f| filter_kind(f).map(|k| (f, k))).collect();
    let mut widgets: Vec<&str> = Vec::new();
    for (f, k) in &filtered {
        widgets.push(match k {
            FilterKind::Exact if dict(f).is_some() => "DictFilter",
            FilterKind::Exact if relation(f).is_some() => "RelationFilter",
            FilterKind::Exact => "BoolFilter",
            FilterKind::Contains => "TextFilter",
            FilterKind::Range => "RangeFilter",
        });
    }
    if any(&|f| relation(f).is_some()) {
        widgets.push("RelationSelect");
    }
    if any(&|f| relation(f).is_some() && f.in_list) {
        widgets.push("RelationLabel");
    }
    if usize::from(searchable) + filtered.len() > 3 {
        widgets.push("MoreFilters");
    }
    widgets.sort_unstable();
    widgets.dedup();
    if !widgets.is_empty() {
        writeln!(imports, "import {{ {} }} from '@/components/record-filters'", widgets.join(", ")).unwrap();
    }
    if searchable {
        imports.push_str("import { SearchInput } from '@/components/search-input'\n");
    }
    if has_input {
        imports.push_str("import { Input } from '@/components/ui/input'\n");
    }
    if has_bool {
        imports.push_str("import { Label } from '@/components/ui/label'\n");
        imports.push_str("import { Switch } from '@/components/ui/switch'\n");
    }
    if has_text {
        imports.push_str("import { Textarea } from '@/components/ui/textarea'\n");
    }
    // Sorted after '@/i18n'… is not required by the linter; keep dict next to other lib imports.
    let mut lib_imports = String::new();
    match (has_dict_form, has_dict_list) {
        (true, true) => lib_imports.push_str("import { DictSelect, DictTag } from '@/lib/dict'\n"),
        (true, false) => lib_imports.push_str("import { DictSelect } from '@/lib/dict'\n"),
        _ => {}
    }
    if !filtered.is_empty() {
        lib_imports.push_str("import { filterParams } from '@/lib/record-filters'\n");
    }

    let mut ts_fields = String::new();
    let mut defaults = String::new();
    let mut body = String::new();
    let mut form_fields = String::new();
    for f in fields {
        let n = &f.name;
        let null = if optional(f) { " | null" } else { "" };
        writeln!(ts_fields, "  {n}: {}{null}", ts_type(f)).unwrap();
        let (default, value) = match f.kind {
            Kind::Bool => (format!("row?.{n} ?? false"), format!("v.{n}")),
            _ if is_number(f) => (
                format!("row?.{n} != null ? String(row.{n}) : ''"),
                if optional(f) { format!("v.{n} === '' ? null : Number(v.{n})") } else { format!("Number(v.{n})") },
            ),
            Kind::DateTime => {
                (format!("toLocalInput(row?.{n} ?? null)"), format!("v.{n} ? new Date(v.{n}).toISOString() : null"))
            }
            Kind::Date => (format!("row?.{n} ?? ''"), format!("v.{n} || null")),
            _ => (format!("row?.{n} ?? ''"), format!("v.{n}")),
        };
        writeln!(defaults, "    {n}: {default},").unwrap();
        writeln!(body, "        {n}: {value},").unwrap();

        let id = format!("f-{n}");
        let required = if f.required { " required" } else { "" };
        let on_change = format!("onChange={{(e) => form.set('{n}', e.target.value)}}");
        let control = match f.kind {
            Kind::Bool => {
                writeln!(
                    form_fields,
                    "          <Label className=\"font-normal\">\n            <Switch checked={{form.value.{n}}} onCheckedChange={{(on) => form.set('{n}', on)}} />\n            {{{}}}\n          </Label>",
                    js(f.title.trim())
                )
                .unwrap();
                continue;
            }
            Kind::Text => format!("<Textarea id=\"{id}\" value={{form.value.{n}}} {on_change}{required} />"),
            _ if dict(f).is_some() => format!(
                "<DictSelect code={} value={{form.value.{n}}} onChange={{(v) => form.set('{n}', v)}} className=\"w-full\" />",
                js(dict(f).unwrap())
            ),
            _ if relation(f).is_some() => format!(
                "<RelationSelect id=\"{id}\" source={} value={{form.value.{n}}} onChange={{(v) => form.set('{n}', v)}}{required} />",
                js(&format!("/plugins/{}/options", relation(f).unwrap()))
            ),
            Kind::Date => format!("<Input id=\"{id}\" type=\"date\" value={{form.value.{n}}} {on_change}{required} />"),
            Kind::DateTime => {
                format!("<Input id=\"{id}\" type=\"datetime-local\" value={{form.value.{n}}} {on_change}{required} />")
            }
            Kind::Float => {
                format!(
                    "<Input id=\"{id}\" type=\"number\" step=\"any\" value={{form.value.{n}}} {on_change}{required} />"
                )
            }
            Kind::Int | Kind::BigInt => {
                format!(
                    "<Input id=\"{id}\" type=\"number\" step=\"1\" value={{form.value.{n}}} {on_change}{required} />"
                )
            }
            Kind::String => format!("<Input id=\"{id}\" value={{form.value.{n}}} {on_change}{required} />"),
        };
        let html_for = if dict(f).is_some() { String::new() } else { format!(" htmlFor=\"{id}\"") };
        writeln!(
            form_fields,
            "          <Field label={{{}}}{html_for}>\n            {control}\n          </Field>",
            js(f.title.trim())
        )
        .unwrap();
    }

    let mut columns = String::new();
    let mut first = true;
    for f in fields.iter().filter(|f| f.in_list) {
        let n = &f.name;
        let dash = "<span className=\"text-muted-foreground\">–</span>";
        let cell = match f.kind {
            _ if dict(f).is_some() => format!("<DictTag code={} value={{r.{n}}} />", js(dict(f).unwrap())),
            _ if relation(f).is_some() => format!(
                "<RelationLabel source={} value={{r.{n}}} />",
                js(&format!("/plugins/{}/options", relation(f).unwrap()))
            ),
            Kind::Bool => format!(
                "(r.{n} ? <Check className=\"size-4 text-emerald-600\" /> : <Minus className=\"size-4 text-muted-foreground\" />)"
            ),
            Kind::DateTime => {
                format!("<span className=\"whitespace-nowrap\">{{r.{n} ? formatTime(r.{n}) : '–'}}</span>")
            }
            Kind::Text => format!("<span className=\"line-clamp-2 max-w-80\">{{r.{n} ?? '–'}}</span>"),
            _ if is_number(f) => format!("<span className=\"tabular-nums\">{{r.{n} ?? '–'}}</span>"),
            _ if optional(f) => format!("<span>{{r.{n} || {dash}}}</span>"),
            _ => format!("<span>{{r.{n}}}</span>"),
        };
        let extra = if first { ", fixed: true" } else { "" };
        let class = if is_number(f) { ", className: 'text-right'" } else { "" };
        writeln!(columns, "    {{ id: '{n}', header: {}{extra}{class}, cell: (r) => {cell} }},", js(f.title.trim()))
            .unwrap();
        first = false;
    }
    if spec.timestamps {
        columns.push_str("    { id: 'created_at', header: t.common.created, cell: (r) => <span className=\"whitespace-nowrap text-muted-foreground\">{formatTime(r.created_at)}</span> },\n");
        ts_fields.push_str("  created_at: string\n  updated_at: string\n");
    }

    let helpers = if has_datetime {
        "/** An ISO time as the `datetime-local` input's local value. */\nfunction toLocalInput(iso: string | null) {\n  if (!iso) return ''\n  const d = new Date(iso)\n  return new Date(d.getTime() - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 16)\n}\n\n"
    } else {
        ""
    };
    // (control, the filter keys it sets)
    let mut controls: Vec<(String, Vec<String>)> = Vec::new();
    if searchable {
        controls.push((
            "<SearchInput value={keyword} onChange={(k) => { paging.reset(); setKeyword(k) }} placeholder={t.common.search} />".to_owned(),
            Vec::new(),
        ));
    }
    for (f, k) in &filtered {
        let (n, label) = (&f.name, js(f.title.trim()));
        let one = format!("label={{{label}}} value={{filter('{n}')}} onChange={{(v) => setFilter({{ {n}: v }})}}");
        let keys = if *k == FilterKind::Range { vec![format!("{n}_from"), format!("{n}_to")] } else { vec![n.clone()] };
        let control = match k {
            FilterKind::Exact if dict(f).is_some() => format!("<DictFilter code={} {one} />", js(dict(f).unwrap())),
            FilterKind::Exact if relation(f).is_some() => {
                format!("<RelationFilter source={} {one} />", js(&format!("/plugins/{}/options", relation(f).unwrap())))
            }
            FilterKind::Exact => format!("<BoolFilter {one} />"),
            FilterKind::Contains => format!("<TextFilter {one} />"),
            FilterKind::Range => format!(
                "<RangeFilter type=\"{}\" label={{{label}}} from={{filter('{n}_from')}} to={{filter('{n}_to')}} onChange={{(a, b) => setFilter({{ {n}_from: a, {n}_to: b }})}} />",
                if is_number(f) { "number" } else { "date" }
            ),
        };
        controls.push((control, keys));
    }
    // Up to three controls sit in the toolbar; past that, two do and the rest go behind a button.
    let (inline, more) = if controls.len() > 3 { controls.split_at(2) } else { controls.split_at(controls.len()) };
    let mut items: Vec<String> = inline.iter().map(|(c, _)| c.clone()).collect();
    if !more.is_empty() {
        let keys: Vec<String> = more.iter().flat_map(|(_, k)| k.iter().map(|k| js(k))).collect();
        let clear: Vec<String> = more.iter().flat_map(|(_, k)| k.iter().map(|k| format!("{k}: ''"))).collect();
        let inner: String = more.iter().map(|(c, _)| format!("                  {c}\n")).collect();
        items.push(format!(
            "<MoreFilters filters={{filters}} keys={{[{}]}} onClear={{() => setFilter({{ {} }})}}>\n{inner}                </MoreFilters>",
            keys.join(", "),
            clear.join(", ")
        ));
    }
    let filters = match items.len() {
        0 => String::new(),
        1 => format!("            filters={{{}}}\n", items[0]),
        _ => format!(
            "            filters={{\n              <>\n{}              </>\n            }}\n",
            items.iter().map(|c| format!("                {c}\n")).collect::<String>()
        ),
    };
    let datetime_filters: Vec<String> =
        filtered.iter().filter(|(f, _)| f.kind == Kind::DateTime).map(|(f, _)| js(&f.name)).collect();
    let filter_state = if filtered.is_empty() {
        "  const params = { keyword }\n".to_owned()
    } else {
        let dt =
            if datetime_filters.is_empty() { String::new() } else { format!(", [{}]", datetime_filters.join(", ")) };
        format!(
            "  const [filters, setFilters] = useState<Record<string, string>>({{}})\n  const filter = (k: string) => filters[k] ?? ''\n  const setFilter = (patch: Record<string, string>) => {{\n    paging.reset()\n    setFilters((f) => ({{ ...f, ...patch }}))\n  }}\n  const params = {{ keyword, ...filterParams(filters{dt}) }}\n"
        )
    };
    let uses_format_time = has_datetime || spec.timestamps;
    let page = fill(
        template,
        &[
            ("__ICONS__", icons.join(", ")),
            ("__IMPORTS__", imports),
            ("__TITLE_JS__", js(spec.title.trim())),
            ("__TS_FIELDS__", ts_fields),
            ("__HELPERS__", helpers.into()),
            ("__FORM_DEFAULTS__", defaults),
            ("__BODY__", body),
            ("__FORM_FIELDS__", form_fields),
            ("__COLUMNS__", columns),
            (
                "__PAGE_DESC__",
                if spec.description.trim().is_empty() {
                    String::new()
                } else {
                    format!(" description={{{}}}", js(spec.description.trim()))
                },
            ),
            ("__FILTERS__", filters),
            ("__FILTER_STATE__", filter_state),
            ("__TABLE__", spec.table()),
            ("__PASCAL__", pascal.into()),
            ("__NAME__", spec.name.clone()),
        ],
    );
    let page =
        page.replace("import { api } from '@/lib/api'\n", &format!("import {{ api }} from '@/lib/api'\n{lib_imports}"));
    if uses_format_time {
        page
    } else {
        page.replace("import { errorMessage, formatTime } from", "import { errorMessage } from")
    }
}

#[cfg(test)]
mod template_tests {
    use super::*;

    #[test]
    fn extra_templates_add_files_inside_the_feature() {
        let extra = Extra::parse(
            "api",
            "@target web/src/pages/plugins/__NAME__/api.ts\nexport const T = __TITLE_JS__ // __FIELD_NAMES__\n",
        )
        .unwrap();
        assert_eq!(extra.target, "web/src/pages/plugins/__NAME__/api.ts");
        assert!(Extra::check_target(&extra.target).is_ok());
        for bad in [
            "web/src/main.tsx",
            "server/src/plugins/__NAME__/../../lib.rs",
            "server/src/plugins/__NAME__/mod.rs",
            "web/src/pages/plugins/__NAME__/",
        ] {
            assert!(Extra::check_target(bad).is_err(), "{bad}");
        }
        let spec: Spec = serde_json::from_value(serde_json::json!({
            "name": "notice", "title": "Notices", "fields": [{"name": "body", "title": "Body", "kind": "text"}]
        }))
        .unwrap();
        let mut t = Templates::builtin();
        t.extras.push(extra);
        let files = render_with(&spec, &t);
        let api = files.iter().find(|f| f.path == "web/src/pages/plugins/notice/api.ts").unwrap();
        assert_eq!(api.content, "export const T = \"Notices\" // body\n");
    }

    #[test]
    fn placeholders_are_found_once_each() {
        assert_eq!(placeholders("a __X__ b __LONG_NAME__ __X__ __dirname ____"), ["__X__", "__LONG_NAME__"]);
        assert!(placeholders(ENTITY).contains(&"__ENTITY_FIELDS__".to_owned()));
    }

    #[test]
    fn split_plugin_templates_emit_api_dto_service() {
        let spec: Spec = serde_json::from_value(serde_json::json!({
            "name": "widget", "title": "Widgets", "tenant": true,
            "fields": [{"name": "title", "title": "Title", "kind": "string", "required": true}]
        }))
        .unwrap();
        let paths: Vec<_> = render_with(&spec, &Templates::builtin()).into_iter().map(|f| f.path).collect();
        for path in [
            "server/src/plugins/widget/mod.rs",
            "server/src/plugins/widget/api.rs",
            "server/src/plugins/widget/dto.rs",
            "server/src/plugins/widget/service.rs",
            "server/src/plugins/widget/entity.rs",
            "web/src/pages/plugins/widget/index.tsx",
        ] {
            assert!(paths.contains(&path.to_owned()), "missing {path}");
        }
        let service = render_with(&spec, &Templates::builtin())
            .into_iter()
            .find(|f| f.path.ends_with("service.rs"))
            .unwrap();
        assert!(service.content.contains("tenant::scope"));
        assert!(service.content.contains("tenant::for_new"));
    }
}
