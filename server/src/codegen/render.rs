//! Fills the templates in `templates/`. Each `__PLACEHOLDER__` is replaced once per file; user
//! text goes in as escaped string literals only.

use std::fmt::Write;

use super::{FieldSpec, GeneratedFile, IdKind, Kind, Spec, pascal};

const ENTITY: &str = include_str!("templates/entity.rs.tpl");
const MODULE: &str = include_str!("templates/mod.rs.tpl");
const PAGE: &str = include_str!("templates/page.tsx.tpl");

/// A Rust string literal.
fn rs(s: &str) -> String {
    format!("{s:?}")
}

/// A JS string literal.
fn js(s: &str) -> String {
    serde_json::to_string(s).expect("strings serialize")
}

fn fill(template: &str, pairs: &[(&str, String)]) -> String {
    let mut out = template.to_owned();
    for (key, value) in pairs {
        debug_assert!(out.contains(key), "{key} missing");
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

/// The value to store for a request field.
fn set_value(f: &FieldSpec) -> String {
    match (is_text(f), optional(f)) {
        (true, true) => format!("crate::api::users::non_empty(req.{})", f.name),
        (true, false) => format!("req.{}.trim().to_owned()", f.name),
        _ => format!("req.{}", f.name),
    }
}

pub fn render(spec: &Spec) -> Vec<GeneratedFile> {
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
    if spec.timestamps {
        entity_fields.push_str("    pub created_at: chrono::DateTime<chrono::FixedOffset>,\n");
        entity_fields.push_str("    pub updated_at: chrono::DateTime<chrono::FixedOffset>,\n");
    }
    let has_float = spec.fields.iter().any(|f| f.kind == Kind::Float);
    let entity = fill(
        ENTITY,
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
    let description = if spec.description.trim().is_empty() { spec.title.trim() } else { spec.description.trim() };
    let module = fill(
        MODULE,
        &[
            ("__TITLE_DOC__", spec.title.trim().replace(['\n', '\r'], " ")),
            ("__CONDITION__", if searchable.is_empty() { String::new() } else { "Condition, ".into() }),
            ("__PASCAL__", pascal.clone()),
            ("__TITLE__", rs(spec.title.trim())),
            ("__ICON__", rs(&spec.icon)),
            ("__DESCRIPTION__", rs(description)),
            ("__REQ_FIELDS__", req_fields),
            ("__VALIDATE__", validate),
            ("__QUERY_MUT__", if searchable.is_empty() { "let ".into() } else { "let mut ".into() }),
            ("__SEARCH__", search),
            ("__NOW__", if spec.timestamps { "    let now = chrono::Utc::now();\n".into() } else { String::new() }),
            ("__CREATE_SETS__", create_sets),
            ("__UPDATE_SETS__", update_sets),
            ("__ID__", id.into()),
            ("__ID_INTO__", if spec.id_kind == IdKind::Int { ".into()".into() } else { String::new() }),
            ("__NAME__", name.clone()),
        ],
    );

    vec![
        GeneratedFile { path: format!("server/src/plugins/{name}/mod.rs"), content: module },
        GeneratedFile { path: format!("server/src/plugins/{name}/entity.rs"), content: entity },
        GeneratedFile { path: format!("web/src/pages/plugins/{name}/index.tsx"), content: page(spec, &pascal) },
    ]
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

fn page(spec: &Spec, pascal: &str) -> String {
    let fields = &spec.fields;
    let any = |p: &dyn Fn(&FieldSpec) -> bool| fields.iter().any(p);
    let has_dict_form = any(&|f| dict(f).is_some());
    let has_dict_list = any(&|f| dict(f).is_some() && f.in_list);
    let has_bool = any(&|f| f.kind == Kind::Bool);
    let has_bool_list = any(&|f| f.kind == Kind::Bool && f.in_list);
    let has_input = any(&|f| f.kind != Kind::Bool && f.kind != Kind::Text && dict(f).is_none());
    let has_text = any(&|f| f.kind == Kind::Text);
    let has_datetime = any(&|f| f.kind == Kind::DateTime);
    let searchable = any(&|f| f.searchable);

    let mut icons = vec!["Pencil", "Plus", "Trash2"];
    if has_bool_list {
        icons.extend(["Check", "Minus"]);
    }
    icons.sort_unstable();
    let mut imports = String::new();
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
    let filters = if searchable {
        "            filters={<SearchInput value={keyword} onChange={(k) => { paging.reset(); setKeyword(k) }} placeholder={t.common.search} />}\n"
    } else {
        ""
    };
    let uses_format_time = has_datetime || spec.timestamps;
    let page = fill(
        PAGE,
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
            ("__FILTERS__", filters.into()),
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
