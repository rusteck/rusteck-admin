//! Reads an existing table's columns, to start a spec from it.

use sea_orm::{ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, Statement};
use serde::Serialize;
use utoipa::ToSchema;

use super::{FieldSpec, IdKind, Kind, Spec};

/// Tables in the current database (schema, on PostgreSQL).
pub async fn tables(db: &DatabaseConnection) -> Result<Vec<String>, DbErr> {
    let backend = db.get_database_backend();
    let sql = match backend {
        DatabaseBackend::Sqlite => {
            "SELECT name AS t FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name"
        }
        DatabaseBackend::Postgres => {
            "SELECT table_name::text AS t FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_type = 'BASE TABLE' ORDER BY table_name"
        }
        _ => {
            "SELECT table_name AS t FROM information_schema.tables \
             WHERE table_schema = database() AND table_type = 'BASE TABLE' ORDER BY table_name"
        }
    };
    let rows = db.query_all_raw(Statement::from_string(backend, sql)).await?;
    rows.iter().map(|r| r.try_get::<String>("", "t")).collect()
}

/// A column as the database describes it.
pub struct Col {
    pub name: String,
    /// The database's type name, lower-cased.
    pub ty: String,
    pub nullable: bool,
}

/// `table`'s columns in order. Only call with a name from [`tables`].
pub async fn columns(db: &DatabaseConnection, table: &str) -> Result<Vec<Col>, DbErr> {
    let backend = db.get_database_backend();
    let stmt = match backend {
        // PRAGMA takes no bind parameters; the name was checked against `tables()`.
        DatabaseBackend::Sqlite => Statement::from_string(
            backend,
            format!("SELECT name AS c, type AS ty, \"notnull\" = 0 AS nullable FROM pragma_table_info('{table}')"),
        ),
        DatabaseBackend::Postgres => Statement::from_sql_and_values(
            backend,
            "SELECT column_name::text AS c, data_type::text AS ty, is_nullable = 'YES' AS nullable \
             FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = $1 \
             ORDER BY ordinal_position",
            [table.into()],
        ),
        _ => Statement::from_sql_and_values(
            backend,
            // `column_type` keeps `tinyint(1)`, MySQL's boolean.
            "SELECT column_name AS c, column_type AS ty, is_nullable = 'YES' AS nullable \
             FROM information_schema.columns WHERE table_schema = database() AND table_name = ? \
             ORDER BY ordinal_position",
            [table.into()],
        ),
    };
    let rows = db.query_all_raw(stmt).await?;
    rows.iter()
        .map(|r| {
            Ok(Col {
                name: r.try_get("", "c")?,
                ty: r.try_get::<String>("", "ty")?.to_lowercase(),
                nullable: r
                    .try_get::<bool>("", "nullable")
                    .or_else(|_| r.try_get::<i32>("", "nullable").map(|n| n != 0))?,
            })
        })
        .collect()
}

/// The field kind a database type maps to.
pub fn kind_of(ty: &str) -> Kind {
    let has = |s: &str| ty.contains(s);
    if has("bool") || ty == "tinyint(1)" {
        Kind::Bool
    } else if has("timestamp") || has("datetime") {
        Kind::DateTime
    } else if has("date") {
        Kind::Date
    } else if has("bigint") || ty == "integer" || has("int8") {
        // SQLite's INTEGER is 64-bit.
        Kind::BigInt
    } else if has("int") || has("serial") {
        Kind::Int
    } else if has("real") || has("double") || has("float") || has("numeric") || has("decimal") {
        Kind::Float
    } else if has("text") || has("clob") || has("json") {
        Kind::Text
    } else {
        Kind::String
    }
}

#[derive(Serialize, ToSchema)]
pub struct Imported {
    pub spec: Spec,
    /// Columns left out, with why.
    pub skipped: Vec<String>,
}

/// A spec for `table`, or `None` when it doesn't exist. Requires an integer `id` primary key.
pub async fn import(db: &DatabaseConnection, table: &str) -> Result<Option<Result<Imported, String>>, DbErr> {
    if !tables(db).await?.iter().any(|t| t == table) {
        return Ok(None);
    }
    let cols = columns(db, table).await?;
    let backend = db.get_database_backend();
    let Some(id) = cols.iter().find(|c| c.name == "id") else {
        return Ok(Some(Err(format!("{table} has no id column"))));
    };
    let id_kind = match kind_of(&id.ty) {
        Kind::BigInt if !(backend == DatabaseBackend::Postgres && id.ty == "integer") => IdKind::BigInt,
        Kind::BigInt | Kind::Int => IdKind::Int,
        _ => return Ok(Some(Err(format!("{table}.id is not an integer")))),
    };
    let has = |n: &str| cols.iter().any(|c| c.name == n && kind_of(&c.ty) == Kind::DateTime);
    let timestamps = has("created_at") && has("updated_at");
    // An existing table is scoped to tenants only if it already has the column.
    let tenant = cols.iter().any(|c| c.name == "tenant_id");
    let mut skipped = Vec::new();
    let mut fields = Vec::new();
    for c in &cols {
        if c.name == "id" || c.name == "tenant_id" || (timestamps && (c.name == "created_at" || c.name == "updated_at"))
        {
            continue;
        }
        if !super::is_ident(&c.name) || super::RESERVED_FIELDS.contains(&c.name.as_str()) {
            skipped.push(format!("{}: not usable as a field name", c.name));
            continue;
        }
        let mut kind = kind_of(&c.ty);
        // PostgreSQL `integer` is 32-bit.
        if kind == Kind::BigInt && backend == DatabaseBackend::Postgres && c.ty == "integer" {
            kind = Kind::Int;
        }
        fields.push(FieldSpec {
            title: c.name.replace('_', " "),
            name: c.name.clone(),
            kind,
            required: !c.nullable,
            searchable: kind == Kind::String && fields.iter().filter(|f: &&FieldSpec| f.searchable).count() < 2,
            in_list: kind != Kind::Text,
            dict: None,
            filter: matches!(kind, Kind::Bool | Kind::Date | Kind::DateTime),
            relation: None,
        });
    }
    let name: String = table.trim_start_matches("plugin_").chars().take(30).collect();
    Ok(Some(Ok(Imported {
        spec: Spec {
            name: name.trim_end_matches('_').to_owned(),
            title: name.replace('_', " "),
            description: String::new(),
            icon: "Box".into(),
            table: Some(table.to_owned()),
            id_kind,
            timestamps,
            tenant,
            fields,
            database: None,
        },
        skipped,
    })))
}
