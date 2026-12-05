//! Demo: build a synthetic history in memory and print the key lines.

use std::io::Write;

use crate::catalog::{load_limits, Catalog, Limits};
use crate::cli::{DEFAULT_CATALOG, DEFAULT_LIMITS};
use crate::date::Date;
use crate::error::Error;
use crate::inventory::{self, GiveResult};
use crate::report::render_low;
use crate::store::Store;

/// (date, item, size, packs): 29 donations. One recount follows, 30 moves in all.
const RECEIVES: &[(&str, &str, &str, i64)] = &[
    ("2026-04-20", "diapers", "N", 6),
    ("2026-05-03", "diapers", "N", 4),
    ("2026-04-22", "diapers", "1", 3),
    ("2026-04-20", "diapers", "2", 10),
    ("2026-05-06", "diapers", "2", 6),
    ("2026-04-20", "diapers", "3", 12),
    ("2026-05-10", "diapers", "3", 6),
    ("2026-05-24", "diapers", "3", 5),
    ("2026-04-20", "diapers", "4", 12),
    ("2026-04-20", "diapers", "5", 20),
    ("2026-04-20", "diapers", "6", 15),
    ("2026-04-21", "pull-ups", "3T-4T", 10),
    ("2026-05-08", "pull-ups", "3T-4T", 10),
    ("2026-04-21", "pull-ups", "4T-5T", 15),
    ("2026-04-21", "pads", "regular", 15),
    ("2026-05-05", "pads", "regular", 10),
    ("2026-04-21", "pads", "overnight", 20),
    ("2026-04-22", "adult briefs", "S", 12),
    ("2026-04-22", "adult briefs", "M", 12),
    ("2026-04-22", "adult briefs", "L", 12),
    ("2026-04-22", "adult briefs", "XL", 12),
    ("2026-04-22", "wipes", "", 20),
    ("2026-05-12", "wipes", "", 20),
    ("2026-04-22", "soap", "", 20),
    ("2026-05-03", "soap", "", 10),
    ("2026-05-20", "soap", "", 10),
    ("2026-04-22", "toothpaste", "", 20),
    ("2026-05-14", "toothpaste", "", 10),
    ("2026-04-22", "shampoo", "", 30),
];

/// (date, item, size, counted packs, reason)
const ADJUSTS: &[(&str, &str, &str, i64, &str)] = &[("2026-05-25", "shampoo", "", 28, "shelf recount")];

/// (date, household, item, size, packs, coordinator note; "" means no note)
const VISITS: &[(&str, &str, &str, &str, i64, &str)] = &[
    ("2026-04-22", "H-0012", "shampoo", "", 1, ""),
    ("2026-04-28", "H-0008", "pads", "overnight", 1, ""),
    ("2026-05-03", "H-0001", "pull-ups", "4T-5T", 1, ""),
    ("2026-05-05", "H-0001", "diapers", "3", 2, ""),
    ("2026-05-06", "H-0003", "soap", "", 2, ""),
    ("2026-05-08", "H-0002", "diapers", "3", 2, ""),
    ("2026-05-09", "H-0006", "pads", "regular", 2, ""),
    ("2026-05-10", "H-0009", "diapers", "N", 2, ""),
    ("2026-05-12", "H-0003", "diapers", "3", 2, ""),
    ("2026-05-12", "H-0009", "diapers", "1", 2, ""),
    ("2026-05-14", "H-0011", "diapers", "2", 2, ""),
    ("2026-05-15", "H-0004", "diapers", "3", 2, ""),
    ("2026-05-18", "H-0005", "pull-ups", "3T-4T", 2, ""),
    ("2026-05-19", "H-0001", "diapers", "3", 2, ""),
    ("2026-05-20", "H-0010", "diapers", "1", 2, ""), // cut by stock
    ("2026-05-20", "H-0011", "adult briefs", "M", 1, ""),
    ("2026-05-22", "H-0005", "diapers", "3", 2, ""),
    ("2026-05-24", "H-0010", "diapers", "N", 2, ""),
    ("2026-05-25", "H-0007", "wipes", "", 2, ""),
    ("2026-05-26", "H-0006", "diapers", "3", 2, ""),
    ("2026-05-27", "H-0004", "soap", "", 2, ""),
    ("2026-05-28", "H-0012", "diapers", "2", 2, ""),
    ("2026-05-29", "H-0002", "diapers", "3", 2, ""),
    ("2026-05-30", "H-0002", "toothpaste", "", 3, "coordinator approved extra"),
    ("2026-06-01", "H-0008", "diapers", "3", 1, ""),
];

/// One event of the synthetic history.
enum Event {
    Receive(usize),
    Adjust(usize),
    Give(usize),
}

fn day(text: &str) -> Date {
    Date::parse(text).unwrap_or_else(|| Date::from_day_number(0))
}

pub fn today() -> Date {
    day("2026-06-01")
}

/// The built-in catalog and limits.
pub fn sample_data() -> Result<(Catalog, Limits), Error> {
    let catalog = Catalog::from_json(DEFAULT_CATALOG)?;
    let limits = load_limits(DEFAULT_LIMITS, &catalog)?;
    Ok((catalog, limits))
}

/// Load the synthetic history in date order: donations, then recounts, then visits on each day.
/// Return the results of the gifts.
pub fn build(store: &mut Store, catalog: &Catalog, limits: &Limits) -> Result<Vec<GiveResult>, Error> {
    let mut events: Vec<(String, u8, Event)> = Vec::new();
    for (n, r) in RECEIVES.iter().enumerate() {
        events.push((r.0.to_string(), 0, Event::Receive(n)));
    }
    for (n, a) in ADJUSTS.iter().enumerate() {
        events.push((a.0.to_string(), 1, Event::Adjust(n)));
    }
    for (n, v) in VISITS.iter().enumerate() {
        events.push((v.0.to_string(), 2, Event::Give(n)));
    }
    // A stable sort keeps the list order inside one day and kind.
    events.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut results = Vec::new();
    for (date, _, event) in &events {
        let on = day(date);
        match event {
            Event::Receive(n) => {
                let (_, item, size, qty) = RECEIVES[*n];
                inventory::receive(store, catalog, on, item, size, &qty.to_string(), "donation drive")?;
            }
            Event::Adjust(n) => {
                let (_, item, size, count, reason) = ADJUSTS[*n];
                inventory::adjust(store, catalog, on, item, size, &count.to_string(), reason)?;
            }
            Event::Give(n) => {
                let (_, household, item, size, qty, note) = VISITS[*n];
                let force = if note.is_empty() { None } else { Some(note) };
                results.push(inventory::give(store, catalog, limits, on, household, item, size, &qty.to_string(), force)?);
            }
        }
    }
    Ok(results)
}

/// Print the demo lines. The demo always exits 0.
pub fn run_demo(out: &mut dyn Write) -> Result<i32, Error> {
    let (catalog, limits) = sample_data()?;
    let mut store = Store::new();
    build(&mut store, &catalog, &limits)?;
    let now = today();
    let _ = writeln!(out, "Hygiene bank, today {}", now.long());
    let rows = inventory::low_stock(&store, &catalog, &limits, now, 2.0);
    for line in render_low(&rows, false) {
        let _ = writeln!(out, "{}", line);
    }
    let res = inventory::give(&mut store, &catalog, &limits, now, "H-0007", "wipes", "", "1", None)?;
    if res.code == "HYG002" {
        if let (Some(last), Some(next)) = (res.last_visit, res.next_date) {
            let _ = writeln!(
                out,
                "H-0007 cannot take wipes today: last visit {}, next date {}.",
                last.short(),
                next.short()
            );
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_data_shape() {
        let (catalog, limits) = sample_data().unwrap();
        let mut store = Store::new();
        let results = build(&mut store, &catalog, &limits).unwrap();
        assert_eq!(store.moves.iter().filter(|m| m.kind != "give").count(), 30);
        assert_eq!(store.visits.len(), 25);
        let mut households: Vec<String> = store.visits.iter().map(|v| v.household.clone()).collect();
        households.sort();
        households.dedup();
        assert_eq!(households.len(), 12);
        assert_eq!(store.visits.iter().filter(|v| v.override_used).count(), 1);
        let codes: Vec<String> = results.iter().filter(|r| !r.code.is_empty()).map(|r| r.code.clone()).collect();
        assert_eq!(codes, vec!["HYG001".to_string()]);
    }

    #[test]
    fn stock_equals_moves_in_minus_visits() {
        let (catalog, limits) = sample_data().unwrap();
        let mut store = Store::new();
        build(&mut store, &catalog, &limits).unwrap();
        for (item, size) in catalog.keys() {
            let added: i64 = store.moves.iter().filter(|m| m.item == item && m.size == size && m.kind != "give").map(|m| m.delta).sum();
            let given: i64 = store.visits.iter().filter(|v| v.item == item && v.size == size).map(|v| v.qty).sum();
            assert_eq!(store.stock(&item, &size), added - given, "{} {}", item, size);
        }
    }

    #[test]
    fn demo_prints_four_lines() {
        let mut out: Vec<u8> = Vec::new();
        assert_eq!(run_demo(&mut out).unwrap(), 0);
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            vec![
                "Hygiene bank, today Jun 01, 2026",
                "OUT       Diapers size 1. Size 2 has plenty (12 weeks).",
                "LOW       Diapers size 3: 6 packs left, about 1.4 weeks. Ask donors for size 3.",
                "H-0007 cannot take wipes today: last visit May 25, next date Jun 08.",
            ]
        );
    }
}
