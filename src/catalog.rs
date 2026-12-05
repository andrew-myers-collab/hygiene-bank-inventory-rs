//! The item catalog (catalog.json) and the visit limits (limits.csv).

use std::collections::HashMap;

use crate::error::{upper_first, Error};
use crate::json::{self, Json};

/// Item types and their sizes, in file order. An item with no sizes uses size "".
#[derive(Debug, Clone)]
pub struct Catalog {
    pub items: Vec<(String, Vec<String>)>,
}

impl Catalog {
    /// Read the catalog from the text of catalog.json.
    pub fn from_json(text: &str) -> Result<Catalog, Error> {
        let bad = |why: String| Error::Input(format!("catalog file: {}", why));
        let doc = json::parse(text).map_err(bad)?;
        let list = match doc.get("items") {
            Some(Json::Arr(list)) => list.clone(),
            _ => return Err(Error::Input("catalog file: no \"items\" list".to_string())),
        };
        let mut items: Vec<(String, Vec<String>)> = Vec::new();
        for entry in list {
            let name = match entry.get("name") {
                Some(Json::Str(s)) => s.clone(),
                _ => return Err(Error::Input("catalog file: an item has no name".to_string())),
            };
            let mut sizes = Vec::new();
            if let Some(Json::Arr(values)) = entry.get("sizes") {
                for v in values {
                    match v {
                        Json::Str(s) => sizes.push(s.clone()),
                        _ => {
                            return Err(Error::Input(format!(
                                "catalog file: a size of {} is not text",
                                name
                            )))
                        }
                    }
                }
            }
            // A repeated name replaces the sizes and keeps the first place.
            match items.iter().position(|it| it.0 == name) {
                Some(i) => items[i].1 = sizes,
                None => items.push((name, sizes)),
            }
        }
        Ok(Catalog { items })
    }

    pub fn names(&self) -> Vec<String> {
        self.items.iter().map(|it| it.0.clone()).collect()
    }

    pub fn sizes(&self, item: &str) -> Vec<String> {
        match self.items.iter().find(|it| it.0 == item) {
            Some(it) => it.1.clone(),
            None => Vec::new(),
        }
    }

    /// All (item, size) pairs in catalog order.
    pub fn keys(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (item, sizes) in &self.items {
            if sizes.is_empty() {
                out.push((item.clone(), String::new()));
            } else {
                for s in sizes {
                    out.push((item.clone(), s.clone()));
                }
            }
        }
        out
    }

    /// Find the catalog item and size for user text. Case and outer spaces do not matter.
    pub fn resolve(&self, item: &str, size: &str) -> Result<(String, String), Error> {
        let name = item.trim().to_lowercase();
        let sizes = match self.items.iter().find(|it| it.0 == name) {
            Some(it) => it.1.clone(),
            None => {
                return Err(Error::rule(
                    "HYG003",
                    &format!("unknown item '{}'. Valid items: {}", item, self.names().join(", ")),
                ))
            }
        };
        let size = size.trim();
        if sizes.is_empty() {
            if !size.is_empty() {
                return Err(Error::rule(
                    "HYG003",
                    &format!("{} has no sizes; leave out --size", name),
                ));
            }
            return Ok((name, String::new()));
        }
        if !size.is_empty() {
            let wanted = size.to_lowercase();
            for s in &sizes {
                if s.to_lowercase() == wanted {
                    return Ok((name, s.clone()));
                }
            }
        }
        Err(Error::rule(
            "HYG003",
            &format!("unknown size '{}' for {}. Valid sizes: {}", size, name, sizes.join(", ")),
        ))
    }

    /// Display name, for example "Diapers size 3" or "Wipes".
    pub fn label(&self, item: &str, size: &str) -> String {
        let name = upper_first(&item.to_lowercase());
        if size.is_empty() {
            name
        } else {
            format!("{} size {}", name, size)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    pub max_per_visit: i64,
    pub min_days_between: i64,
    pub min_stock_packs: i64,
}

pub type Limits = HashMap<(String, String), Limit>;

pub const LIMIT_COLUMNS: [&str; 5] = [
    "item",
    "size",
    "max_per_visit",
    "min_days_between",
    "min_stock_packs",
];

/// Split CSV text into records. Each record has the number of the last line it used.
/// A blank line gives an empty record.
pub fn read_csv(text: &str) -> Vec<(usize, Vec<String>)> {
    let mut records = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut started = false;
    let mut line = 0;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if quoted {
            if c == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    field.push('"');
                    i += 1;
                } else {
                    quoted = false;
                }
            } else {
                if c == '\n' {
                    line += 1;
                }
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
            started = true;
        } else if c == ',' {
            fields.push(field.clone());
            field.clear();
            started = true;
        } else if c == '\n' || c == '\r' {
            if c == '\r' && i + 1 < chars.len() && chars[i + 1] == '\n' {
                i += 1;
            }
            line += 1;
            if started || !field.is_empty() {
                fields.push(field.clone());
            }
            records.push((line, fields.clone()));
            fields.clear();
            field.clear();
            started = false;
        } else {
            field.push(c);
            started = true;
        }
        i += 1;
    }
    if started || !field.is_empty() {
        fields.push(field);
        line += 1;
        records.push((line, fields));
    }
    records
}

fn whole_number(text: &str) -> Option<i64> {
    if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse::<i64>().ok()
}

/// Read limits.csv. A bad file gives HYG006 with the line number.
pub fn load_limits(text: &str, catalog: &Catalog) -> Result<Limits, Error> {
    let records = read_csv(text);
    let header_ok = match records.first() {
        Some((_, head)) => {
            head.len() == LIMIT_COLUMNS.len()
                && head.iter().zip(LIMIT_COLUMNS.iter()).all(|(a, b)| a.as_str() == *b)
        }
        None => false,
    };
    if !header_ok {
        return Err(Error::rule(
            "HYG006",
            &format!("limits file header must be: {}", LIMIT_COLUMNS.join(",")),
        ));
    }
    let mut limits: Limits = HashMap::new();
    for (line, row) in records.iter().skip(1) {
        if row.is_empty() {
            continue;
        }
        let cell = |n: usize| -> String { row.get(n).cloned().unwrap_or_default() };
        let key = match catalog.resolve(&cell(0), &cell(1)) {
            Ok(k) => k,
            Err(Error::Rule { message, .. }) => {
                return Err(Error::rule(
                    "HYG006",
                    &format!("limits file line {}: {}", line, message),
                ))
            }
            Err(other) => return Err(other),
        };
        let mut nums: Vec<i64> = Vec::new();
        for col in 2..5 {
            match whole_number(cell(col).trim()) {
                Some(n) => nums.push(n),
                None => {
                    return Err(Error::rule(
                        "HYG006",
                        &format!(
                            "limits file line {}: {} must be a whole number",
                            line, LIMIT_COLUMNS[col]
                        ),
                    ))
                }
            }
        }
        if nums[0] < 1 {
            return Err(Error::rule(
                "HYG006",
                &format!("limits file line {}: max_per_visit must be 1 or more", line),
            ));
        }
        if limits.contains_key(&key) {
            let text = format!("limits file line {}: duplicate row for {} {}", line, key.0, key.1);
            return Err(Error::rule("HYG006", text.trim()));
        }
        limits.insert(
            key,
            Limit {
                max_per_visit: nums[0],
                min_days_between: nums[1],
                min_stock_packs: nums[2],
            },
        );
    }
    Ok(limits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Catalog {
        Catalog::from_json(include_str!("../samples/catalog.json")).unwrap()
    }

    #[test]
    fn keys_in_catalog_order() {
        let keys = catalog().keys();
        assert_eq!(keys.len(), 19);
        assert_eq!(keys[0], ("diapers".to_string(), "N".to_string()));
        assert_eq!(keys[9], ("wipes".to_string(), String::new()));
    }

    #[test]
    fn resolve_ignores_case_and_spaces() {
        let c = catalog();
        assert_eq!(c.resolve(" Diapers ", "n").unwrap(), ("diapers".to_string(), "N".to_string()));
        assert_eq!(c.resolve("WIPES", "").unwrap(), ("wipes".to_string(), String::new()));
    }

    #[test]
    fn hyg003_unknown_item_and_size() {
        let c = catalog();
        assert_eq!(c.resolve("gum", "").unwrap_err().code(), "HYG003");
        let e = c.resolve("diapers", "9").unwrap_err();
        assert_eq!(
            e,
            Error::rule("HYG003", "unknown size '9' for diapers. Valid sizes: N, 1, 2, 3, 4, 5, 6")
        );
        assert_eq!(c.resolve("diapers", "").unwrap_err().code(), "HYG003");
        assert_eq!(c.resolve("wipes", "2").unwrap_err().code(), "HYG003");
    }

    #[test]
    fn label_text() {
        let c = catalog();
        assert_eq!(c.label("adult briefs", "XL"), "Adult briefs size XL");
        assert_eq!(c.label("pull-ups", "3T-4T"), "Pull-ups size 3T-4T");
        assert_eq!(c.label("wipes", ""), "Wipes");
    }

    #[test]
    fn limits_from_sample_file() {
        let l = load_limits(include_str!("../samples/limits.csv"), &catalog()).unwrap();
        let d3 = l.get(&("diapers".to_string(), "3".to_string())).unwrap();
        assert_eq!((d3.max_per_visit, d3.min_days_between, d3.min_stock_packs), (2, 14, 10));
        assert_eq!(l.len(), 19);
    }

    #[test]
    fn hyg006_bad_limit_files() {
        let head = "item,size,max_per_visit,min_days_between,min_stock_packs\n";
        let cases = [
            ("item,size\nsoap,,1\n".to_string(), "limits file header must be: item,size,max_per_visit,min_days_between,min_stock_packs"),
            (String::new(), "limits file header must be: item,size,max_per_visit,min_days_between,min_stock_packs"),
            (format!("{}gum,,1,7,1\n", head), "limits file line 2: unknown item 'gum'. Valid items: diapers, pull-ups, wipes, pads, soap, toothpaste, shampoo, adult briefs"),
            (format!("{}soap,,two,7,1\n", head), "limits file line 2: max_per_visit must be a whole number"),
            (format!("{}soap,,0,7,1\n", head), "limits file line 2: max_per_visit must be 1 or more"),
            (format!("{}soap,,1,7,1\nsoap,,2,7,1\n", head), "limits file line 3: duplicate row for soap"),
            (format!("{}soap,,1,7,1\n\ndiapers,3,1,-7,1\n", head), "limits file line 4: min_days_between must be a whole number"),
            (format!("{}soap\n", head), "limits file line 2: max_per_visit must be a whole number"),
        ];
        for (text, message) in cases.iter() {
            assert_eq!(load_limits(text, &catalog()).unwrap_err(), Error::rule("HYG006", message));
        }
    }

    #[test]
    fn csv_reader_handles_quotes_and_crlf() {
        let rows = read_csv("a,\"b,c\",\"d\"\"e\"\r\n\r\nx,\n");
        assert_eq!(rows[0], (1, vec!["a".to_string(), "b,c".to_string(), "d\"e".to_string()]));
        assert_eq!(rows[1], (2, Vec::<String>::new()));
        assert_eq!(rows[2], (3, vec!["x".to_string(), String::new()]));
    }
}
