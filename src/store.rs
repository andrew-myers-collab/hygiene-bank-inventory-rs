//! The store: stock moves and visits, kept in one plain text file.
//! Stock is never stored. It is always the sum of the moves.

use std::fs;
use std::path::Path;

use crate::error::Error;

const FIRST_LINE: &str = "hygiene-bank-inventory store 1";

#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    pub move_id: i64,
    pub ts: String,
    pub item: String,
    pub size: String,
    pub delta: i64,
    /// receive, give, or adjust
    pub kind: String,
    pub reference: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Visit {
    pub visit_id: i64,
    pub ts: String,
    pub household: String,
    pub item: String,
    pub size: String,
    pub qty: i64,
    pub override_used: bool,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Store {
    pub moves: Vec<Move>,
    pub visits: Vec<Visit>,
}

fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

fn number(text: &str, path: &str, line: usize) -> Result<i64, Error> {
    text.parse::<i64>()
        .map_err(|_| Error::Input(format!("store file {} line {}: bad number", path, line)))
}

impl Store {
    pub fn new() -> Store {
        Store::default()
    }

    /// Read the store file. A missing or empty file gives an empty store.
    pub fn load(path: &str) -> Result<Store, Error> {
        if !Path::new(path).exists() {
            return Ok(Store::new());
        }
        let text = fs::read_to_string(path)
            .map_err(|e| Error::Input(format!("cannot read store file {}: {}", path, e)))?;
        Store::from_text(&text, path)
    }

    pub fn from_text(text: &str, path: &str) -> Result<Store, Error> {
        let mut store = Store::new();
        let lines: Vec<&str> = text.lines().collect();
        if lines.is_empty() {
            return Ok(store);
        }
        if lines[0] != FIRST_LINE {
            return Err(Error::Input(format!(
                "{} is not a store file of this tool",
                path
            )));
        }
        for (n, line) in lines.iter().enumerate().skip(1) {
            if line.is_empty() {
                continue;
            }
            let f: Vec<String> = line.split('\t').map(unescape).collect();
            let no = n + 1;
            if f[0] == "move" && f.len() == 8 {
                store.moves.push(Move {
                    move_id: number(&f[1], path, no)?,
                    ts: f[2].clone(),
                    item: f[3].clone(),
                    size: f[4].clone(),
                    delta: number(&f[5], path, no)?,
                    kind: f[6].clone(),
                    reference: f[7].clone(),
                });
            } else if f[0] == "visit" && f.len() == 9 {
                store.visits.push(Visit {
                    visit_id: number(&f[1], path, no)?,
                    ts: f[2].clone(),
                    household: f[3].clone(),
                    item: f[4].clone(),
                    size: f[5].clone(),
                    qty: number(&f[6], path, no)?,
                    override_used: f[7] == "1",
                    note: f[8].clone(),
                });
            } else {
                return Err(Error::Input(format!(
                    "store file {} line {}: bad record",
                    path, no
                )));
            }
        }
        Ok(store)
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        out.push_str(FIRST_LINE);
        out.push('\n');
        for m in &self.moves {
            let fields = [
                "move".to_string(),
                m.move_id.to_string(),
                escape(&m.ts),
                escape(&m.item),
                escape(&m.size),
                m.delta.to_string(),
                escape(&m.kind),
                escape(&m.reference),
            ];
            out.push_str(&fields.join("\t"));
            out.push('\n');
        }
        for v in &self.visits {
            let fields = [
                "visit".to_string(),
                v.visit_id.to_string(),
                escape(&v.ts),
                escape(&v.household),
                escape(&v.item),
                escape(&v.size),
                v.qty.to_string(),
                if v.override_used { "1".to_string() } else { "0".to_string() },
                escape(&v.note),
            ];
            out.push_str(&fields.join("\t"));
            out.push('\n');
        }
        out
    }

    pub fn save(&self, path: &str) -> Result<(), Error> {
        fs::write(path, self.to_text())
            .map_err(|e| Error::Input(format!("cannot write store file {}: {}", path, e)))
    }

    /// Packs on hand for one item and size.
    pub fn stock(&self, item: &str, size: &str) -> i64 {
        self.moves
            .iter()
            .filter(|m| m.item == item && m.size == size)
            .map(|m| m.delta)
            .sum()
    }

    /// Add a stock move. Return its id.
    pub fn add_move(&mut self, ts: &str, item: &str, size: &str, delta: i64, kind: &str, reference: &str) -> i64 {
        let id = self.moves.iter().map(|m| m.move_id).max().unwrap_or(0) + 1;
        self.moves.push(Move {
            move_id: id,
            ts: ts.to_string(),
            item: item.to_string(),
            size: size.to_string(),
            delta,
            kind: kind.to_string(),
            reference: reference.to_string(),
        });
        id
    }

    /// Add a visit. Return its id.
    pub fn add_visit(&mut self, ts: &str, household: &str, item: &str, size: &str, qty: i64, override_used: bool, note: &str) -> i64 {
        let id = self.visits.iter().map(|v| v.visit_id).max().unwrap_or(0) + 1;
        self.visits.push(Visit {
            visit_id: id,
            ts: ts.to_string(),
            household: household.to_string(),
            item: item.to_string(),
            size: size.to_string(),
            qty,
            override_used,
            note: note.to_string(),
        });
        id
    }

    /// The latest visit date of a household for one item and size, up to and including `until`.
    pub fn last_visit(&self, household: &str, item: &str, size: &str, until: &str) -> Option<String> {
        self.visits
            .iter()
            .filter(|v| v.household == household && v.item == item && v.size == size && v.ts.as_str() <= until)
            .map(|v| v.ts.clone())
            .max()
    }

    /// Packs given from `start` to `end`, both days included.
    pub fn given_between(&self, item: &str, size: &str, start: &str, end: &str) -> i64 {
        self.moves
            .iter()
            .filter(|m| {
                m.kind == "give"
                    && m.item == item
                    && m.size == size
                    && m.ts.as_str() >= start
                    && m.ts.as_str() <= end
            })
            .map(|m| -m.delta)
            .sum()
    }

    /// Visits sorted by date and id, from `since` on when it is given.
    pub fn visits_sorted(&self, since: Option<&str>) -> Vec<Visit> {
        let mut rows: Vec<Visit> = self
            .visits
            .iter()
            .filter(|v| match since {
                Some(s) => v.ts.as_str() >= s,
                None => true,
            })
            .cloned()
            .collect();
        rows.sort_by(|a, b| a.ts.cmp(&b.ts).then(a.visit_id.cmp(&b.visit_id)));
        rows
    }

    /// Moves sorted by id.
    pub fn moves_sorted(&self) -> Vec<Move> {
        let mut rows = self.moves.clone();
        rows.sort_by_key(|m| m.move_id);
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_is_sum_of_moves() {
        let mut s = Store::new();
        s.add_move("2026-06-01", "diapers", "3", 10, "receive", "");
        s.add_move("2026-06-01", "diapers", "3", 5, "receive", "");
        s.add_move("2026-06-01", "diapers", "3", -2, "give", "visit 1");
        s.add_move("2026-06-01", "diapers", "4", 7, "receive", "");
        assert_eq!(s.stock("diapers", "3"), 13);
        assert_eq!(s.stock("diapers", "4"), 7);
        assert_eq!(s.stock("diapers", "5"), 0);
    }

    #[test]
    fn text_round_trip_keeps_tabs_and_new_lines() {
        let mut s = Store::new();
        s.add_move("2026-06-01", "soap", "", 3, "receive", "drive\tA\\B");
        s.add_visit("2026-06-01", "H-0001", "soap", "", 1, true, "line 1\nline 2");
        let back = Store::from_text(&s.to_text(), "x").unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn foreign_file_is_refused() {
        let e = Store::from_text("SQLite format 3\n", "hygiene.db").unwrap_err();
        assert_eq!(e, Error::Input("hygiene.db is not a store file of this tool".to_string()));
        assert_eq!(Store::from_text("", "x").unwrap(), Store::new());
    }

    #[test]
    fn no_personal_fields() {
        // The records hold a household code only: no name, age, address, or child count.
        let text = {
            let mut s = Store::new();
            s.add_visit("2026-06-01", "H-0001", "soap", "", 1, false, "");
            s.to_text()
        };
        let fields: Vec<&str> = text.lines().nth(1).unwrap().split('\t').collect();
        assert_eq!(fields.len(), 9);
    }
}
