//! The rules: receive, adjust, give with visit limits, and the low-stock math.

use crate::catalog::{Catalog, Limits};
use crate::date::Date;
use crate::error::Error;
use crate::store::Store;

/// Days in the use window: today and the 27 days before it.
pub const WINDOW_DAYS: i64 = 28;
/// A neighbor size with more cover than this has "plenty".
pub const PLENTY_WEEKS: f64 = 8.0;

fn all_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// A household code is "H-" and 3 to 6 digits.
pub fn valid_household(code: &str) -> bool {
    match code.strip_prefix("H-") {
        Some(digits) => digits.len() >= 3 && digits.len() <= 6 && all_digits(digits),
        None => false,
    }
}

/// HYG005: a quantity is a whole number greater than 0.
pub fn parse_qty(text: &str) -> Result<i64, Error> {
    let t = text.trim();
    match t.parse::<i64>() {
        Ok(n) if all_digits(t) && n >= 1 => Ok(n),
        _ => Err(Error::rule("HYG005", "quantity must be a whole number greater than 0")),
    }
}

/// Record a donation. Return the item, size, and quantity.
pub fn receive(store: &mut Store, catalog: &Catalog, today: Date, item: &str, size: &str, qty: &str, source: &str) -> Result<(String, String, i64), Error> {
    let (item, size) = catalog.resolve(item, size)?;
    let qty = parse_qty(qty)?;
    store.add_move(&today.iso(), &item, &size, qty, "receive", source);
    Ok((item, size, qty))
}

/// Set counted stock. Write the difference as an adjust move. Return the difference.
pub fn adjust(store: &mut Store, catalog: &Catalog, today: Date, item: &str, size: &str, count: &str, reason: &str) -> Result<i64, Error> {
    let (item, size) = catalog.resolve(item, size)?;
    let count = count.trim();
    let counted = match count.parse::<i64>() {
        Ok(n) if all_digits(count) => n,
        _ => return Err(Error::rule("HYG005", "count must be a whole number, 0 or more")),
    };
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(Error::rule("HYG008", "a reason is required for an adjustment"));
    }
    let diff = counted - store.stock(&item, &size);
    if diff != 0 {
        store.add_move(&today.iso(), &item, &size, diff, "adjust", reason);
    }
    Ok(diff)
}

/// The outcome of one gift.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GiveResult {
    pub requested: i64,
    pub allowed: i64,
    /// Empty when the full request was given.
    pub code: String,
    pub message: String,
    pub last_visit: Option<Date>,
    pub next_date: Option<Date>,
    pub override_used: bool,
}

fn stock_message(have: i64) -> String {
    if have > 0 {
        format!("only {} in stock", have)
    } else {
        "none in stock".to_string()
    }
}

/// Apply the visit limits and record the gift.
/// `force_note` lets a coordinator go over a limit, never over the stock.
pub fn give(store: &mut Store, catalog: &Catalog, limits: &Limits, today: Date, household: &str, item: &str, size: &str, qty: &str, force_note: Option<&str>) -> Result<GiveResult, Error> {
    if !valid_household(household) {
        return Err(Error::rule("HYG004", "household code must look like H-0042 (H- and 3 to 6 digits)"));
    }
    let (item, size) = catalog.resolve(item, size)?;
    let qty = parse_qty(qty)?;
    let have = store.stock(&item, &size);
    let limit = limits.get(&(item.clone(), size.clone())).copied();
    let note = match force_note {
        Some(n) if n.trim().is_empty() => {
            return Err(Error::rule("HYG005", "the override note cannot be empty"))
        }
        Some(n) => n.trim().to_string(),
        None => String::new(),
    };
    let mut res = GiveResult {
        requested: qty,
        ..GiveResult::default()
    };
    if force_note.is_some() {
        res.allowed = qty.min(have);
        res.override_used = true;
        if res.allowed < qty {
            res.code = "HYG001".to_string();
            res.message = stock_message(have);
        }
    } else {
        let last = store.last_visit(household, &item, &size, &today.iso());
        if let (Some(lim), Some(last)) = (limit, last) {
            if let Some(last_date) = Date::parse(&last) {
                if today.days_since(&last_date) < lim.min_days_between {
                    let next = last_date.add_days(lim.min_days_between);
                    res.code = "HYG002".to_string();
                    res.message = format!(
                        "this household received this item on {}; the next date is {}",
                        last_date.short(),
                        next.short()
                    );
                    res.last_visit = Some(last_date);
                    res.next_date = Some(next);
                    return Ok(res);
                }
            }
        }
        let cap = match limit {
            Some(lim) => qty.min(lim.max_per_visit),
            None => qty,
        };
        res.allowed = cap.min(have);
        if res.allowed < qty {
            if have < cap {
                res.code = "HYG001".to_string();
                res.message = stock_message(have);
            } else {
                res.code = "HYG007".to_string();
                res.message = format!("the limit is {} per visit", cap);
            }
        }
    }
    if res.allowed > 0 {
        let ts = today.iso();
        let visit = store.add_visit(&ts, household, &item, &size, res.allowed, res.override_used, &note);
        store.add_move(&ts, &item, &size, -res.allowed, "give", &format!("visit {}", visit));
    }
    Ok(res)
}

/// Packs given in the last 28 days up to and including today, divided by 4.
pub fn weekly_use(store: &Store, item: &str, size: &str, today: Date) -> f64 {
    let start = today.add_days(-(WINDOW_DAYS - 1)).iso();
    store.given_between(item, size, &start, &today.iso()) as f64 / 4.0
}

/// Weeks of cover. With no use the cover is infinite.
pub fn cover_weeks(have: i64, weekly: f64) -> f64 {
    if weekly > 0.0 {
        have as f64 / weekly
    } else {
        f64::INFINITY
    }
}

/// One row of the low-stock report.
#[derive(Debug, Clone, PartialEq)]
pub struct LowRow {
    pub item: String,
    pub size: String,
    pub stock: i64,
    pub weekly_use: f64,
    pub cover: f64,
    /// OUT or LOW
    pub status: String,
    pub sentence: String,
}

/// Stock, weekly use, and cover of one item and size.
#[derive(Debug, Clone)]
struct Level {
    item: String,
    size: String,
    stock: i64,
    weekly_use: f64,
    cover: f64,
}

/// Low items: OUT first, then cover ascending; "no recent use" goes last.
pub fn low_stock(store: &Store, catalog: &Catalog, limits: &Limits, today: Date, weeks: f64) -> Vec<LowRow> {
    let levels: Vec<Level> = catalog
        .keys()
        .into_iter()
        .map(|(item, size)| {
            let stock = store.stock(&item, &size);
            let used = weekly_use(store, &item, &size, today);
            Level {
                cover: cover_weeks(stock, used),
                item,
                size,
                stock,
                weekly_use: used,
            }
        })
        .collect();
    let mut rows: Vec<LowRow> = Vec::new();
    for level in &levels {
        let min_stock = match limits.get(&(level.item.clone(), level.size.clone())) {
            Some(lim) => lim.min_stock_packs,
            None => 0,
        };
        if !(level.stock < min_stock || level.cover < weeks) {
            continue;
        }
        let status = if level.stock == 0 { "OUT" } else { "LOW" };
        rows.push(LowRow {
            item: level.item.clone(),
            size: level.size.clone(),
            stock: level.stock,
            weekly_use: level.weekly_use,
            cover: level.cover,
            status: status.to_string(),
            sentence: sentence(catalog, level, status, &levels),
        });
    }
    // The sort is stable, so rows with equal keys stay in catalog order.
    rows.sort_by(|a, b| {
        let a_out = a.status != "OUT";
        let b_out = b.status != "OUT";
        a_out
            .cmp(&b_out)
            .then(a.cover.partial_cmp(&b.cover).unwrap_or(std::cmp::Ordering::Equal))
    });
    rows
}

/// "no recent use" for infinite cover, else the weeks with `places` decimals.
pub fn cover_text(cover: f64, places: usize) -> String {
    if cover.is_infinite() {
        "no recent use".to_string()
    } else {
        format!("{:.*}", places, cover)
    }
}

fn sentence(catalog: &Catalog, level: &Level, status: &str, levels: &[Level]) -> String {
    let label = catalog.label(&level.item, &level.size);
    if status == "OUT" {
        let mut parts = vec![format!("{}.", label)];
        if !level.size.is_empty() {
            let sizes = catalog.sizes(&level.item);
            if let Some(n) = sizes.iter().position(|s| *s == level.size) {
                // Look at the next size down, then the next size up.
                let mut near: Vec<String> = Vec::new();
                if n > 0 {
                    near.push(sizes[n - 1].clone());
                }
                if n + 1 < sizes.len() {
                    near.push(sizes[n + 1].clone());
                }
                for other in near {
                    let found = levels.iter().find(|l| l.item == level.item && l.size == other);
                    if let Some(l) = found {
                        if l.stock > 0 && l.cover > PLENTY_WEEKS {
                            let shown = if l.cover.is_infinite() {
                                "no recent use".to_string()
                            } else {
                                format!("{:.0} weeks", l.cover)
                            };
                            parts.push(format!("Size {} has plenty ({}).", other, shown));
                        }
                    }
                }
            }
        }
        return parts.join(" ");
    }
    let unit = if level.stock == 1 { "pack" } else { "packs" };
    let when = if level.cover.is_infinite() {
        "no recent use".to_string()
    } else {
        format!("about {:.1} weeks", level.cover)
    };
    let ask = if level.size.is_empty() {
        level.item.clone()
    } else {
        format!("size {}", level.size)
    };
    format!("{}: {} {} left, {}. Ask donors for {}.", label, level.stock, unit, when, ask)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_limits;

    fn setup() -> (Store, Catalog, Limits) {
        let catalog = Catalog::from_json(include_str!("../samples/catalog.json")).unwrap();
        let limits = load_limits(include_str!("../samples/limits.csv"), &catalog).unwrap();
        (Store::new(), catalog, limits)
    }

    fn day(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn today() -> Date {
        day("2026-06-01")
    }

    fn put(s: &mut Store, c: &Catalog, item: &str, size: &str, qty: i64, on: Date) {
        receive(s, c, on, item, size, &qty.to_string(), "").unwrap();
    }

    fn gift(s: &mut Store, c: &Catalog, l: &Limits, hh: &str, item: &str, size: &str, qty: i64, on: Date) -> GiveResult {
        give(s, c, l, on, hh, item, size, &qty.to_string(), None).unwrap()
    }

    fn stock_all(s: &mut Store, c: &Catalog) {
        for (item, size) in c.keys() {
            put(s, c, &item, &size, 30, day("2026-01-01"));
        }
    }

    fn recount(s: &mut Store, c: &Catalog, item: &str, size: &str, count: i64) {
        adjust(s, c, today(), item, size, &count.to_string(), "test recount").unwrap();
    }

    #[test]
    fn allowed_quantity_within_limits() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "diapers", "3", 20, today());
        let r = gift(&mut s, &c, &l, "H-0001", "diapers", "3", 2, today());
        assert_eq!((r.allowed, r.code.as_str()), (2, ""));
        assert_eq!(s.stock("diapers", "3"), 18);
    }

    #[test]
    fn hyg002_window_day_13_refused_day_14_allowed() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "diapers", "3", 20, day("2026-05-01"));
        gift(&mut s, &c, &l, "H-0001", "diapers", "3", 2, day("2026-05-18"));
        assert_eq!(gift(&mut s, &c, &l, "H-0001", "diapers", "3", 2, today()).allowed, 2);
        gift(&mut s, &c, &l, "H-0002", "diapers", "3", 2, day("2026-05-19"));
        let no = gift(&mut s, &c, &l, "H-0002", "diapers", "3", 2, today());
        assert_eq!((no.allowed, no.code.as_str()), (0, "HYG002"));
        assert_eq!(no.next_date, Some(day("2026-06-02")));
        assert_eq!(no.message, "this household received this item on May 19; the next date is Jun 02");
    }

    #[test]
    fn hyg002_does_not_block_other_size_or_household() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "diapers", "3", 20, today());
        put(&mut s, &c, "diapers", "4", 20, today());
        gift(&mut s, &c, &l, "H-0001", "diapers", "3", 2, today());
        assert_eq!(gift(&mut s, &c, &l, "H-0001", "diapers", "4", 2, today()).allowed, 2);
        assert_eq!(gift(&mut s, &c, &l, "H-0002", "diapers", "3", 2, today()).allowed, 2);
        put(&mut s, &c, "wipes", "", 20, today());
        gift(&mut s, &c, &l, "H-0001", "wipes", "", 1, today());
        assert_eq!(gift(&mut s, &c, &l, "H-0001", "wipes", "", 1, today()).code, "HYG002");
    }

    #[test]
    fn hyg001_cut_by_stock_and_zero_stock() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "diapers", "3", 1, today());
        let r = gift(&mut s, &c, &l, "H-0001", "diapers", "3", 2, today());
        assert_eq!((r.allowed, r.code.as_str(), r.message.as_str()), (1, "HYG001", "only 1 in stock"));
        let r = gift(&mut s, &c, &l, "H-0002", "diapers", "3", 1, today());
        assert_eq!((r.allowed, r.message.as_str()), (0, "none in stock"));
        assert_eq!(s.visits.len(), 1);
    }

    #[test]
    fn hyg007_cut_by_visit_limit() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "diapers", "3", 1, today());
        assert_eq!(gift(&mut s, &c, &l, "H-0001", "diapers", "3", 5, today()).code, "HYG001");
        put(&mut s, &c, "diapers", "3", 10, today());
        let r = gift(&mut s, &c, &l, "H-0002", "diapers", "3", 5, today());
        assert_eq!((r.allowed, r.code.as_str(), r.message.as_str()), (2, "HYG007", "the limit is 2 per visit"));
    }

    #[test]
    fn override_goes_over_limit_not_over_stock() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "toothpaste", "", 20, today());
        let r = give(&mut s, &c, &l, today(), "H-0001", "toothpaste", "", "5", Some(" coordinator approved ")).unwrap();
        assert_eq!((r.allowed, r.override_used), (5, true));
        assert_eq!((s.visits[0].override_used, s.visits[0].note.as_str()), (true, "coordinator approved"));
        let mut s2 = Store::new();
        put(&mut s2, &c, "toothpaste", "", 2, today());
        let r = give(&mut s2, &c, &l, today(), "H-0001", "toothpaste", "", "5", Some("extra")).unwrap();
        assert_eq!((r.allowed, r.code.as_str()), (2, "HYG001"));
        let e = give(&mut s2, &c, &l, today(), "H-0001", "toothpaste", "", "1", Some("  ")).unwrap_err();
        assert_eq!(e.code(), "HYG005");
    }

    #[test]
    fn hyg004_household_pattern() {
        let (mut s, c, l) = setup();
        for bad in ["H-12", "h-0001", "0001", "H-1234567", "H-00A1", ""] {
            let e = give(&mut s, &c, &l, today(), bad, "soap", "", "1", None).unwrap_err();
            assert_eq!(e.code(), "HYG004", "{}", bad);
        }
        put(&mut s, &c, "soap", "", 5, today());
        assert_eq!(gift(&mut s, &c, &l, "H-123", "soap", "", 1, today()).allowed, 1);
        assert_eq!(gift(&mut s, &c, &l, "H-123456", "soap", "", 1, today()).allowed, 1);
    }

    #[test]
    fn hyg005_quantity_check() {
        for bad in ["0", "-1", "1.5", "two", "", "2 3", "+3"] {
            assert_eq!(parse_qty(bad).unwrap_err().code(), "HYG005", "{}", bad);
        }
        assert_eq!(parse_qty(" 7 ").unwrap(), 7);
        assert_eq!(parse_qty("007").unwrap(), 7);
    }

    #[test]
    fn hyg008_adjust_needs_reason_and_writes_difference() {
        let (mut s, c, _) = setup();
        put(&mut s, &c, "soap", "", 10, today());
        assert_eq!(adjust(&mut s, &c, today(), "soap", "", "7", "recount").unwrap(), -3);
        assert_eq!(s.stock("soap", ""), 7);
        let kinds: Vec<String> = s.moves.iter().map(|m| m.kind.clone()).collect();
        assert_eq!(kinds, vec!["receive".to_string(), "adjust".to_string()]);
        assert_eq!(adjust(&mut s, &c, today(), "soap", "", "7", "same").unwrap(), 0);
        assert_eq!(s.moves.len(), 2);
        assert_eq!(adjust(&mut s, &c, today(), "soap", "", "5", "  ").unwrap_err().code(), "HYG008");
        assert_eq!(adjust(&mut s, &c, today(), "soap", "", "x", "r").unwrap_err().code(), "HYG005");
    }

    #[test]
    fn weekly_use_window_edges() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "soap", "", 100, day("2026-01-01"));
        gift(&mut s, &c, &l, "H-0001", "soap", "", 2, today().add_days(-28));
        gift(&mut s, &c, &l, "H-0002", "soap", "", 2, today().add_days(-27));
        gift(&mut s, &c, &l, "H-0003", "soap", "", 2, today());
        assert_eq!(weekly_use(&s, "soap", "", today()), 1.0);
    }

    #[test]
    fn cover_math_and_infinite_cover() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "diapers", "3", 20, day("2026-01-01"));
        for (n, hh) in ["H-0001", "H-0002", "H-0003", "H-0004"].iter().enumerate() {
            gift(&mut s, &c, &l, hh, "diapers", "3", 2, today().add_days(-(n as i64)));
        }
        let w = weekly_use(&s, "diapers", "3", today());
        assert_eq!(w, 2.0);
        assert_eq!(cover_weeks(s.stock("diapers", "3"), w), 6.0);
        assert!(cover_weeks(5, 0.0).is_infinite());
    }

    #[test]
    fn low_when_below_min_stock() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "wipes", "", 9, today());
        let rows = low_stock(&s, &c, &l, today(), 2.0);
        let row = rows.iter().find(|r| r.item == "wipes").unwrap();
        assert_eq!(row.status, "LOW");
        assert_eq!(row.sentence, "Wipes: 9 packs left, no recent use. Ask donors for wipes.");
        let mut s2 = Store::new();
        put(&mut s2, &c, "wipes", "", 50, today());
        assert!(low_stock(&s2, &c, &l, today(), 2.0).iter().all(|r| r.item != "wipes"));
    }

    #[test]
    fn out_first_then_cover_ascending_no_use_last() {
        let (mut s, c, l) = setup();
        stock_all(&mut s, &c);
        gift(&mut s, &c, &l, "H-0001", "diapers", "3", 2, today().add_days(-2));
        gift(&mut s, &c, &l, "H-0002", "diapers", "3", 2, today().add_days(-1));
        gift(&mut s, &c, &l, "H-0003", "diapers", "4", 2, today().add_days(-1));
        recount(&mut s, &c, "diapers", "3", 5);
        recount(&mut s, &c, "diapers", "4", 1);
        recount(&mut s, &c, "wipes", "", 5);
        recount(&mut s, &c, "diapers", "6", 0);
        let rows = low_stock(&s, &c, &l, today(), 3.0);
        let got: Vec<(String, String, String)> = rows.iter().map(|r| (r.status.clone(), r.item.clone(), r.size.clone())).collect();
        let want = vec![
            ("OUT".to_string(), "diapers".to_string(), "6".to_string()),
            ("LOW".to_string(), "diapers".to_string(), "4".to_string()),
            ("LOW".to_string(), "diapers".to_string(), "3".to_string()),
            ("LOW".to_string(), "wipes".to_string(), String::new()),
        ];
        assert_eq!(got, want);
        assert!(rows[3].cover.is_infinite());
    }

    #[test]
    fn plenty_hint_needs_more_than_8_weeks() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "diapers", "2", 40, day("2026-01-01"));
        gift(&mut s, &c, &l, "H-0001", "diapers", "2", 2, day("2026-05-30"));
        gift(&mut s, &c, &l, "H-0002", "diapers", "2", 2, day("2026-05-31"));
        let rows = low_stock(&s, &c, &l, today(), 2.0);
        let one = rows.iter().find(|r| r.item == "diapers" && r.size == "1").unwrap();
        assert_eq!(one.sentence, "Diapers size 1. Size 2 has plenty (36 weeks).");

        let mut s2 = Store::new();
        put(&mut s2, &c, "diapers", "2", 9, day("2026-01-01"));
        gift(&mut s2, &c, &l, "H-0001", "diapers", "2", 1, day("2026-05-30"));
        gift(&mut s2, &c, &l, "H-0002", "diapers", "2", 2, day("2026-05-31"));
        let rows = low_stock(&s2, &c, &l, today(), 2.0);
        let one = rows.iter().find(|r| r.item == "diapers" && r.size == "1").unwrap();
        assert_eq!(one.sentence, "Diapers size 1.");
    }

    #[test]
    fn custom_weeks_and_sentence_numbers() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "diapers", "3", 14, day("2026-01-01"));
        gift(&mut s, &c, &l, "H-0001", "diapers", "3", 2, day("2026-05-29"));
        gift(&mut s, &c, &l, "H-0002", "diapers", "3", 2, day("2026-05-30"));
        let pick = |rows: Vec<LowRow>| -> Vec<LowRow> { rows.into_iter().filter(|r| r.item == "diapers" && r.size == "3").collect() };
        assert!(pick(low_stock(&s, &c, &l, today(), 2.0)).is_empty());
        let low = pick(low_stock(&s, &c, &l, today(), 12.0));
        assert_eq!(low.len(), 1);
        assert_eq!(low[0].sentence, "Diapers size 3: 10 packs left, about 10.0 weeks. Ask donors for size 3.");
    }

    #[test]
    fn single_pack_sentence() {
        let (mut s, c, l) = setup();
        put(&mut s, &c, "shampoo", "", 1, today());
        let rows = low_stock(&s, &c, &l, today(), 2.0);
        let row = rows.iter().find(|r| r.item == "shampoo").unwrap();
        assert_eq!(row.sentence, "Shampoo: 1 pack left, no recent use. Ask donors for shampoo.");
    }
}
