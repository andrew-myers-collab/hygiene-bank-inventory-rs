//! Text reports and CSV export.

use std::fs;
use std::path::Path;

use crate::catalog::{Catalog, Limits};
use crate::date::Date;
use crate::error::Error;
use crate::inventory::{cover_text, low_stock, LowRow};
use crate::store::Store;

/// Low-stock lines. With `detail`, each row gets a second line with the numbers.
pub fn render_low(rows: &[LowRow], detail: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for r in rows {
        lines.push(format!("{:<10}{}", r.status, r.sentence));
        if detail {
            lines.push(format!(
                "{:<10}stock {}, weekly use {:.2}, cover {}",
                "",
                r.stock,
                r.weekly_use,
                if r.cover.is_infinite() {
                    cover_text(r.cover, 1)
                } else {
                    format!("{} weeks", cover_text(r.cover, 1))
                }
            ));
        }
    }
    if lines.is_empty() {
        lines.push("Nothing is low.".to_string());
    }
    lines
}

pub fn catalog_lines(catalog: &Catalog) -> Vec<String> {
    catalog
        .items
        .iter()
        .map(|(item, sizes)| {
            if sizes.is_empty() {
                format!("{}: no sizes", item)
            } else {
                format!("{}: {}", item, sizes.join(", "))
            }
        })
        .collect()
}

pub fn stock_table(store: &Store, catalog: &Catalog) -> Vec<String> {
    let mut lines = vec![format!("{:<14}{:<10}{:>6}", "Item", "Size", "Packs")];
    for (item, size) in catalog.keys() {
        let shown = if size.is_empty() { "-".to_string() } else { size.clone() };
        lines.push(format!("{:<14}{:<10}{:>6}", item, shown, store.stock(&item, &size)));
    }
    lines
}

pub fn visits_report(store: &Store, catalog: &Catalog, since: Option<Date>) -> Vec<String> {
    let since_text = since.map(|d| d.iso());
    let rows = store.visits_sorted(since_text.as_deref());
    let mut lines = vec![format!("{:<8}{:<11}{:<26}{:>5}", "Date", "Household", "Item", "Packs")];
    let mut overrides = 0;
    for v in &rows {
        let shown = match Date::parse(&v.ts) {
            Some(d) => d.short(),
            None => v.ts.clone(),
        };
        lines.push(format!(
            "{:<8}{:<11}{:<26}{:>5}",
            shown,
            v.household,
            catalog.label(&v.item, &v.size),
            v.qty
        ));
        if v.override_used {
            overrides += 1;
            lines.push(format!("        OVERRIDE: {}", v.note));
        }
    }
    lines.push(format!("Visits: {}. Overrides: {}.", rows.len(), overrides));
    lines
}

/// A float in the same text form as Python's repr, for example 2.0, 0.75, 1.43.
pub fn py_float(x: f64) -> String {
    let s = format!("{}", x);
    if s.contains('.') || s.contains("inf") || s.contains("NaN") {
        s
    } else {
        format!("{}.0", s)
    }
}

/// Round to 2 places the way Python's round(x, 2) does, then show it as Python would.
pub fn py_round2(x: f64) -> String {
    let rounded: f64 = format!("{:.2}", x).parse().unwrap_or(x);
    py_float(rounded)
}

/// One CSV field. Quote it only when it holds a comma, a quote, or a line end.
pub fn csv_field(text: &str) -> String {
    if text.contains(',') || text.contains('"') || text.contains('\n') || text.contains('\r') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// CSV text with CRLF line ends, as Python's csv module writes it.
pub fn csv_text(head: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    let head_fields: Vec<String> = head.iter().map(|h| csv_field(h)).collect();
    out.push_str(&head_fields.join(","));
    out.push_str("\r\n");
    for row in rows {
        let fields: Vec<String> = row.iter().map(|f| csv_field(f)).collect();
        out.push_str(&fields.join(","));
        out.push_str("\r\n");
    }
    out
}

/// Write the four CSV files to `out`. Return the file names in sorted order.
pub fn export(store: &Store, catalog: &Catalog, limits: &Limits, today: Date, out: &str) -> Result<Vec<String>, Error> {
    let dir = Path::new(out);
    fs::create_dir_all(dir).map_err(|e| Error::Input(format!("cannot make folder {}: {}", out, e)))?;
    let low = low_stock(store, catalog, limits, today, 2.0);

    let stock_rows: Vec<Vec<String>> = catalog
        .keys()
        .into_iter()
        .map(|(item, size)| {
            let n = store.stock(&item, &size);
            vec![item, size, n.to_string()]
        })
        .collect();
    let move_rows: Vec<Vec<String>> = store
        .moves_sorted()
        .into_iter()
        .map(|m| {
            vec![
                m.move_id.to_string(),
                m.ts,
                m.item,
                m.size,
                m.delta.to_string(),
                m.kind,
                m.reference,
            ]
        })
        .collect();
    let visit_rows: Vec<Vec<String>> = store
        .visits_sorted(None)
        .into_iter()
        .map(|v| {
            vec![
                v.visit_id.to_string(),
                v.ts,
                v.household,
                v.item,
                v.size,
                v.qty.to_string(),
                if v.override_used { "1".to_string() } else { "0".to_string() },
                v.note,
            ]
        })
        .collect();
    let low_rows: Vec<Vec<String>> = low
        .into_iter()
        .map(|r| {
            vec![
                r.status,
                r.item,
                r.size,
                r.stock.to_string(),
                py_float(r.weekly_use),
                if r.cover.is_infinite() { String::new() } else { py_round2(r.cover) },
                r.sentence,
            ]
        })
        .collect();

    let files: Vec<(&str, String)> = vec![
        ("low_stock.csv", csv_text(&["status", "item", "size", "stock", "weekly_use", "cover_weeks", "sentence"], &low_rows)),
        ("stock.csv", csv_text(&["item", "size", "packs"], &stock_rows)),
        ("stock_moves.csv", csv_text(&["move_id", "ts", "item", "size", "delta", "kind", "ref"], &move_rows)),
        ("visits.csv", csv_text(&["visit_id", "ts", "household", "item", "size", "qty", "override", "note"], &visit_rows)),
    ];
    let mut names = Vec::new();
    for (name, text) in files {
        let path = dir.join(name);
        fs::write(&path, text).map_err(|e| Error::Input(format!("cannot write {}: {}", name, e)))?;
        names.push(name.to_string());
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(status: &str, sentence: &str, stock: i64, used: f64, cover: f64) -> LowRow {
        LowRow {
            item: "x".to_string(),
            size: String::new(),
            stock,
            weekly_use: used,
            cover,
            status: status.to_string(),
            sentence: sentence.to_string(),
        }
    }

    #[test]
    fn render_low_lines() {
        let r = row("LOW", "Shampoo: 1 pack left, no recent use. Ask donors for shampoo.", 1, 0.0, f64::INFINITY);
        let lines = render_low(&[r.clone()], false);
        assert_eq!(lines, vec!["LOW       Shampoo: 1 pack left, no recent use. Ask donors for shampoo.".to_string()]);
        let detail = render_low(&[r], true);
        assert_eq!(detail[1], "          stock 1, weekly use 0.00, cover no recent use");
        let r2 = row("LOW", "s", 6, 4.25, 6.0 / 4.25);
        assert_eq!(render_low(&[r2], true)[1], "          stock 6, weekly use 4.25, cover 1.4 weeks");
        assert_eq!(render_low(&[], true), vec!["Nothing is low.".to_string()]);
    }

    #[test]
    fn python_float_text() {
        assert_eq!(py_float(2.0), "2.0");
        assert_eq!(py_float(0.75), "0.75");
        assert_eq!(py_float(0.25), "0.25");
        assert_eq!(py_round2(6.0 / 4.25), "1.41");
        assert_eq!(py_round2(8.0), "8.0");
        assert_eq!(py_round2(1.425), "1.43");
        assert_eq!(py_round2(10.0 / 3.0), "3.33");
    }

    #[test]
    fn csv_quotes_only_when_needed() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a, b"), "\"a, b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_text(&["a", "b"], &[vec!["1".to_string(), String::new()]]), "a,b\r\n1,\r\n");
    }
}
