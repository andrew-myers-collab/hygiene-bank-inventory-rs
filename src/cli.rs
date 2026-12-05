//! The command line. Exit codes: 0 ok; 1 a limit blocked or cut the gift; 2 usage or input error.

use std::fs;
use std::io::Write;
use std::path::Path;

use crate::catalog::{load_limits, Catalog};
use crate::date::Date;
use crate::demo;
use crate::error::{upper_first, Error};
use crate::inventory;
use crate::report;
use crate::store::Store;

pub const DEFAULT_CATALOG: &str = include_str!("../samples/catalog.json");
pub const DEFAULT_LIMITS: &str = include_str!("../samples/limits.csv");

const USAGE: &str = "usage: hygiene [-h] [--db DB] [--today TODAY] [--data DATA]\n               {init,catalog,demo,receive,give,adjust,stock,low-stock,visits,export} ...";

const HELP: &str = "Hygiene bank inventory.

Global options (put them before the command):
  --db FILE          store file (default hygiene.db)
  --today YYYY-MM-DD date to use as today
  --data DIR         folder with catalog.json and limits.csv

Commands:
  init                                       create the store file
  catalog                                    print item types and sizes
  demo                                       run the synthetic demo
  receive ITEM [--size S] --qty N [--source TEXT]
                                             record a donation (qty in packs)
  give HOUSEHOLD ITEM [--size S] --qty N     give items at a visit; the tool applies the visit limits
  adjust ITEM [--size S] --count N --reason TEXT
                                             set counted stock
  stock                                      print stock by item and size
  low-stock [--weeks W]                      print the low-stock report
  visits [--since YYYY-MM-DD]                list visits and overrides
  export --out DIR                           write CSV files";

/// Global options and the command with its own arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    pub db: String,
    pub today: Option<Date>,
    pub data: Option<String>,
    pub command: String,
    pub positionals: Vec<String>,
    pub options: Vec<(String, String)>,
}

impl Args {
    /// The last value given for an option, as argparse keeps it.
    pub fn opt(&self, name: &str) -> Option<String> {
        self.options.iter().rev().find(|o| o.0 == name).map(|o| o.1.clone())
    }

    fn opt_or_empty(&self, name: &str) -> String {
        self.opt(name).unwrap_or_default()
    }
}

/// What a command accepts: the number of positionals, the options, and the required options.
fn command_spec(command: &str) -> Option<(usize, Vec<&'static str>, Vec<&'static str>)> {
    match command {
        "init" | "catalog" | "demo" | "stock" => Some((0, vec![], vec![])),
        "receive" => Some((1, vec!["--size", "--qty", "--source"], vec!["--qty"])),
        "give" => Some((2, vec!["--size", "--qty", "--force-note"], vec!["--qty"])),
        "adjust" => Some((1, vec!["--size", "--count", "--reason"], vec!["--count", "--reason"])),
        "low-stock" => Some((0, vec!["--weeks"], vec![])),
        "visits" => Some((0, vec!["--since"], vec![])),
        "export" => Some((0, vec!["--out"], vec!["--out"])),
        _ => None,
    }
}

/// A token that argparse reads as a value, not as an option: "-1" or "-2.5".
fn is_negative_number(text: &str) -> bool {
    let rest = match text.strip_prefix('-') {
        Some(r) => r,
        None => return false,
    };
    !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '.') && rest.chars().filter(|c| *c == '.').count() <= 1 && rest != "."
}

fn looks_like_option(text: &str) -> bool {
    text.starts_with('-') && text.len() > 1 && !is_negative_number(text)
}

fn parse_date(text: &str) -> Result<Date, Error> {
    Date::parse(text).ok_or_else(|| Error::Usage(format!("'{}' is not a date; use YYYY-MM-DD", text)))
}

/// Parse the command line. `Ok(None)` means that help was asked for.
pub fn parse_args(argv: &[String]) -> Result<Option<Args>, Error> {
    let mut args = Args {
        db: "hygiene.db".to_string(),
        today: None,
        data: None,
        command: String::new(),
        positionals: Vec::new(),
        options: Vec::new(),
    };
    let mut i = 0;
    // Global options come before the command.
    while i < argv.len() && looks_like_option(&argv[i]) {
        let token = argv[i].clone();
        if token == "-h" || token == "--help" {
            return Ok(None);
        }
        let (name, inline) = match token.find('=') {
            Some(p) => (token[..p].to_string(), Some(token[p + 1..].to_string())),
            None => (token.clone(), None),
        };
        if name != "--db" && name != "--today" && name != "--data" {
            return Err(Error::Usage(format!("unrecognized arguments: {}", token)));
        }
        let value = match inline {
            Some(v) => v,
            None => {
                i += 1;
                if i >= argv.len() || looks_like_option(&argv[i]) {
                    return Err(Error::Usage(format!("argument {}: expected one argument", name)));
                }
                argv[i].clone()
            }
        };
        match name.as_str() {
            "--db" => args.db = value,
            "--today" => args.today = Some(parse_date(&value)?),
            _ => args.data = Some(value),
        }
        i += 1;
    }
    if i >= argv.len() {
        return Err(Error::Usage("the following arguments are required: command".to_string()));
    }
    args.command = argv[i].clone();
    i += 1;
    let (count, allowed, required) = match command_spec(&args.command) {
        Some(spec) => spec,
        None => {
            return Err(Error::Usage(format!(
                "argument command: invalid choice: '{}'",
                args.command
            )))
        }
    };
    let mut only_positionals = false;
    while i < argv.len() {
        let token = argv[i].clone();
        i += 1;
        if only_positionals || !looks_like_option(&token) {
            args.positionals.push(token);
            continue;
        }
        if token == "--" {
            only_positionals = true;
            continue;
        }
        if token == "-h" || token == "--help" {
            return Ok(None);
        }
        let (name, inline) = match token.find('=') {
            Some(p) => (token[..p].to_string(), Some(token[p + 1..].to_string())),
            None => (token.clone(), None),
        };
        if !allowed.iter().any(|a| *a == name) {
            return Err(Error::Usage(format!("unrecognized arguments: {}", token)));
        }
        let value = match inline {
            Some(v) => v,
            None => {
                if i >= argv.len() || looks_like_option(&argv[i]) {
                    return Err(Error::Usage(format!("argument {}: expected one argument", name)));
                }
                i += 1;
                argv[i - 1].clone()
            }
        };
        args.options.push((name, value));
    }
    if args.positionals.len() < count {
        return Err(Error::Usage("the following arguments are required: a positional argument".to_string()));
    }
    if args.positionals.len() > count {
        return Err(Error::Usage(format!(
            "unrecognized arguments: {}",
            args.positionals[count..].join(" ")
        )));
    }
    for r in required {
        if args.opt(r).is_none() {
            return Err(Error::Usage(format!("the following arguments are required: {}", r)));
        }
    }
    // Check typed options now, as argparse does.
    if let Some(w) = args.opt("--weeks") {
        if w.trim().parse::<f64>().is_err() {
            return Err(Error::Usage(format!("argument --weeks: invalid float value: '{}'", w)));
        }
    }
    if let Some(s) = args.opt("--since") {
        parse_date(&s)?;
    }
    Ok(Some(args))
}

fn say(out: &mut dyn Write, line: &str) {
    let _ = writeln!(out, "{}", line);
}

fn say_all(out: &mut dyn Write, lines: &[String]) {
    for line in lines {
        say(out, line);
    }
}

fn read_file(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(|e| Error::Input(format!("cannot read {}: {}", path.display(), e)))
}

/// Run the tool. Return the exit code.
pub fn run(argv: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let result = parse_args(argv).and_then(|parsed| match parsed {
        None => {
            say(out, USAGE);
            say(out, "");
            say(out, HELP);
            Ok(0)
        }
        Some(args) => execute(&args, out),
    });
    match result {
        Ok(code) => code,
        Err(Error::Rule { code, message }) => {
            let _ = writeln!(err, "{} {}", code, upper_first(&message));
            2
        }
        Err(Error::Usage(message)) => {
            let _ = writeln!(err, "{}\nhygiene: error: {}", USAGE, message);
            2
        }
        Err(Error::Input(message)) => {
            let _ = writeln!(err, "error: {}", message);
            2
        }
    }
}

fn execute(args: &Args, out: &mut dyn Write) -> Result<i32, Error> {
    if args.command == "demo" {
        return demo::run_demo(out);
    }
    let (catalog_text, limits_text) = match &args.data {
        Some(dir) => {
            let dir = Path::new(dir);
            let c = read_file(&dir.join("catalog.json"))?;
            let l = if args.command == "catalog" {
                String::new()
            } else {
                read_file(&dir.join("limits.csv"))?
            };
            (c, l)
        }
        None => (DEFAULT_CATALOG.to_string(), DEFAULT_LIMITS.to_string()),
    };
    let catalog = Catalog::from_json(&catalog_text)?;
    let today = args.today.unwrap_or_else(Date::today_utc);
    if args.command == "catalog" {
        say_all(out, &report::catalog_lines(&catalog));
        return Ok(0);
    }
    let limits = load_limits(&limits_text, &catalog)?;
    let mut store = Store::load(&args.db)?;
    // Like a database file, the store file exists after any command that opens it.
    if !Path::new(&args.db).exists() {
        store.save(&args.db)?;
    }
    let pos = |n: usize| -> String { args.positionals.get(n).cloned().unwrap_or_default() };
    match args.command.as_str() {
        "init" => say(out, &format!("Database ready: {}", args.db)),
        "receive" => {
            let (item, size, qty) = inventory::receive(&mut store, &catalog, today, &pos(0), &args.opt_or_empty("--size"), &args.opt_or_empty("--qty"), &args.opt_or_empty("--source"))?;
            store.save(&args.db)?;
            say(out, &format!(
                "Received {} packs of {}. Stock is now {}.",
                qty,
                catalog.label(&item, &size).to_lowercase(),
                store.stock(&item, &size)
            ));
        }
        "give" => {
            let note = args.opt("--force-note");
            let res = inventory::give(&mut store, &catalog, &limits, today, &pos(0), &pos(1), &args.opt_or_empty("--size"), &args.opt_or_empty("--qty"), note.as_deref())?;
            store.save(&args.db)?;
            let (item, size) = catalog.resolve(&pos(1), &args.opt_or_empty("--size"))?;
            let label = catalog.label(&item, &size).to_lowercase();
            if res.allowed > 0 {
                let extra = if res.override_used { " Override recorded." } else { "" };
                say(out, &format!("Gave {} of {} packs of {} to {}.{}", res.allowed, res.requested, label, pos(0), extra));
            }
            if !res.code.is_empty() {
                say(out, &format!("{} {}. Allowed: {}.", res.code, upper_first(&res.message), res.allowed));
                return Ok(1);
            }
        }
        "adjust" => {
            let count = args.opt_or_empty("--count");
            let diff = inventory::adjust(&mut store, &catalog, today, &pos(0), &args.opt_or_empty("--size"), &count, &args.opt_or_empty("--reason"))?;
            store.save(&args.db)?;
            say(out, &format!("Stock set to {} (change {:+}).", count, diff));
        }
        "stock" => say_all(out, &report::stock_table(&store, &catalog)),
        "low-stock" => {
            let weeks = match args.opt("--weeks") {
                Some(w) => w.trim().parse::<f64>().unwrap_or(2.0),
                None => 2.0,
            };
            let rows = inventory::low_stock(&store, &catalog, &limits, today, weeks);
            say_all(out, &report::render_low(&rows, true));
        }
        "visits" => {
            let since = match args.opt("--since") {
                Some(s) => Some(parse_date(&s)?),
                None => None,
            };
            say_all(out, &report::visits_report(&store, &catalog, since));
        }
        "export" => {
            let dir = args.opt_or_empty("--out");
            let names = report::export(&store, &catalog, &limits, today, &dir)?;
            say(out, &format!("Wrote {} to {}", names.join(", "), dir));
        }
        _ => return Err(Error::Usage(format!("unknown command {}", args.command))),
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(text: &str) -> Vec<String> {
        text.split_whitespace().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_global_and_command_options() {
        let a = parse_args(&argv("--db x.db --today 2026-06-01 give H-0001 diapers --size 3 --qty=2")).unwrap().unwrap();
        assert_eq!(a.db, "x.db");
        assert_eq!(a.today, Date::parse("2026-06-01"));
        assert_eq!(a.command, "give");
        assert_eq!(a.positionals, vec!["H-0001".to_string(), "diapers".to_string()]);
        assert_eq!(a.opt("--qty"), Some("2".to_string()));
    }

    #[test]
    fn negative_number_is_a_value() {
        let a = parse_args(&argv("receive soap --qty -1")).unwrap().unwrap();
        assert_eq!(a.opt("--qty"), Some("-1".to_string()));
    }

    #[test]
    fn usage_errors() {
        for bad in [
            "",
            "frobnicate",
            "--today June stock",
            "give H-0001 soap",
            "receive",
            "stock extra",
            "stock --weeks 2",
            "low-stock --weeks abc",
            "visits --since 2026-13-01",
            "adjust soap --count 3",
            "receive soap --qty",
            "--db",
        ] {
            match parse_args(&argv(bad)) {
                Err(Error::Usage(_)) => {}
                other => panic!("{:?} gave {:?}", bad, other),
            }
        }
        assert_eq!(parse_args(&argv("--help")).unwrap(), None);
    }
}
