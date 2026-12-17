//! Spreadsheet export and import (`.xlsx`).

use std::collections::HashMap;

use axum::{
    http::header,
    response::{IntoResponse, Response},
};
use rust_xlsxwriter::{Color, Format, Workbook};

use crate::error::AppError;

/// Largest import accepted, in data rows.
pub const MAX_IMPORT_ROWS: usize = 5000;
/// Largest export, in rows; filter to get the rest.
pub const MAX_EXPORT_ROWS: u64 = 50_000;

pub enum Cell {
    Text(String),
    Number(f64),
}

impl From<String> for Cell {
    fn from(v: String) -> Self {
        Self::Text(v)
    }
}

impl From<&str> for Cell {
    fn from(v: &str) -> Self {
        Self::Text(v.to_owned())
    }
}

impl From<Option<String>> for Cell {
    fn from(v: Option<String>) -> Self {
        Self::Text(v.unwrap_or_default())
    }
}

impl From<i64> for Cell {
    fn from(v: i64) -> Self {
        Self::Number(v as f64)
    }
}

impl From<f64> for Cell {
    fn from(v: f64) -> Self {
        Self::Number(v)
    }
}

impl From<i32> for Cell {
    fn from(v: i32) -> Self {
        Self::Number(f64::from(v))
    }
}

/// An `.xlsx` file sent as a download.
pub struct Xlsx {
    pub filename: String,
    pub bytes: Vec<u8>,
}

impl IntoResponse for Xlsx {
    fn into_response(self) -> Response {
        let disposition = format!("attachment; filename=\"{}\"", self.filename.replace('"', ""));
        (
            [
                (header::CONTENT_TYPE, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned()),
                (header::CONTENT_DISPOSITION, disposition),
            ],
            self.bytes,
        )
            .into_response()
    }
}

fn xlsx_error(e: rust_xlsxwriter::XlsxError) -> AppError {
    AppError::internal(e)
}

/// One sheet with a bold, frozen header row.
pub fn workbook(sheet: &str, headers: &[&str], rows: Vec<Vec<Cell>>) -> Result<Vec<u8>, AppError> {
    let mut book = Workbook::new();
    let ws = book.add_worksheet();
    ws.set_name(sheet).map_err(xlsx_error)?;
    let bold = Format::new().set_bold().set_background_color(Color::RGB(0xEEF2F7));
    for (c, h) in headers.iter().enumerate() {
        ws.write_string_with_format(0, c as u16, *h, &bold).map_err(xlsx_error)?;
    }
    for (r, row) in rows.into_iter().enumerate() {
        let r = r as u32 + 1;
        for (c, cell) in row.into_iter().enumerate() {
            match cell {
                Cell::Text(s) => ws.write_string(r, c as u16, s),
                Cell::Number(n) => ws.write_number(r, c as u16, n),
            }
            .map_err(xlsx_error)?;
        }
    }
    ws.set_freeze_panes(1, 0).map_err(xlsx_error)?;
    ws.autofit();
    book.save_to_buffer().map_err(xlsx_error)
}

/// Rows of the first sheet keyed by the (lower-cased, trimmed) header row. Each row also carries
/// its spreadsheet row number under `#`. Blank rows are skipped.
pub fn read_rows(bytes: &[u8]) -> Result<Vec<HashMap<String, String>>, AppError> {
    use calamine::{Reader, open_workbook_auto_from_rs};
    let mut book = open_workbook_auto_from_rs(std::io::Cursor::new(bytes))
        .map_err(|_| AppError::bad_request("not a spreadsheet (.xlsx, .xls or .ods)"))?;
    let range = book
        .worksheet_range_at(0)
        .ok_or_else(|| AppError::bad_request("the workbook has no sheets"))?
        .map_err(|_| AppError::bad_request("could not read the first sheet"))?;
    let mut rows = range.rows();
    let headers: Vec<String> = rows
        .next()
        .ok_or_else(|| AppError::bad_request("the sheet is empty"))?
        .iter()
        .map(|c| c.to_string().trim().to_lowercase())
        .collect();
    let mut out = Vec::new();
    for (i, row) in rows.enumerate() {
        let mut map: HashMap<String, String> = headers
            .iter()
            .zip(row)
            .filter(|(h, _)| !h.is_empty())
            .map(|(h, v)| (h.clone(), v.to_string().trim().to_owned()))
            .collect();
        if map.values().all(String::is_empty) {
            continue;
        }
        if out.len() == MAX_IMPORT_ROWS {
            return Err(AppError::bad_request(format!("at most {MAX_IMPORT_ROWS} rows per import")));
        }
        map.insert("#".into(), (i + 2).to_string());
        out.push(map);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let bytes = workbook(
            "Users",
            &["Username", "Phone"],
            vec![
                vec!["alice".into(), 13800138000_i64.into()],
                vec!["".into(), "".into()],
                vec!["bob".into(), "".into()],
            ],
        )
        .unwrap();
        let rows = read_rows(&bytes).unwrap();
        assert_eq!(rows.len(), 2, "blank row skipped");
        assert_eq!(rows[0]["username"], "alice");
        assert_eq!(rows[0]["phone"], "13800138000");
        assert_eq!(rows[1]["#"], "4");
        assert!(read_rows(b"not a workbook").is_err());
    }
}
