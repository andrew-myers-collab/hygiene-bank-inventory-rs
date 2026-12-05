# hygiene-bank-inventory-rs

[![ci](https://github.com/andrew-myers-collab/hygiene-bank-inventory-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/andrew-myers-collab/hygiene-bank-inventory-rs/actions/workflows/ci.yml)

A hygiene bank gives out diapers and personal care items. It often runs out of one size while another size sits on the shelf. This tool keeps stock by item and size, applies the visit limits, and prints a low-stock report that says what to ask donors for. It is a Rust port of the Python project `hygiene-bank-inventory`, with the same rules, message codes, rounding, and exit codes, so that a reader can compare the two implementations. It uses only the Rust standard library.

## Quick start

Needs a stable Rust toolchain (edition 2021). No crates.

```
cargo run --quiet -- demo                                  # build synthetic data and print the key lines
cargo run --quiet -- receive diapers --size 3 --qty 4
cargo run --quiet -- give H-0042 diapers --size 3 --qty 2
cargo run --quiet -- low-stock
cargo test                                                 # run the tests
```

Global options go before the command: `--db FILE` (default `hygiene.db`), `--today YYYY-MM-DD`, `--data DIR` (folder with `catalog.json` and `limits.csv`).
Other commands: `init`, `catalog`, `adjust ITEM [--size S] --count N --reason TEXT`, `stock`, `visits [--since DATE]`, `export --out DIR`.

Exit codes: 0 ok; 1 a limit blocked or reduced the gift (the output says the allowed quantity); 2 usage error, unknown item, or a file that cannot be read.

## Sample output

Output of `cargo run --quiet -- demo` (the same lines as the original demo, checked by the golden test `golden/demo`):

```
Hygiene bank, today Jun 01, 2026
OUT       Diapers size 1. Size 2 has plenty (12 weeks).
LOW       Diapers size 3: 6 packs left, about 1.4 weeks. Ask donors for size 3.
H-0007 cannot take wipes today: last visit May 25, next date Jun 08.
```

Output of `give` inside the wait window (from `golden/edges`):

```
HYG002 This household received this item on May 19; the next date is Jun 02. Allowed: 0.
```

## Visit limits

Each row of `limits.csv` sets, for one item and size: the most packs per visit, the days a household must wait, and the stock level below which the item counts as low.

- `allowed = min(requested, max_per_visit, stock)`.
- `days_between = today - last_visit_date` for the same household, item, and size. Exactly `min_days_between` days is allowed.
- The limit is per item and size. Items with no size use an empty size. An item and size with no row in `limits.csv` has no limit.
- A coordinator can use `--force-note TEXT` to go over a limit. The note is stored with the override flag, and the `visits` report lists every override. The tool never gives more than the stock.

The limits are local policy. Each hygiene bank sets them in `limits.csv`; no standard defines them. The code has no limit values in it.

## Low-stock math

- `weekly_use` = packs given in the last 28 days (today and the 27 days before it) divided by 4.
- `cover` = `stock / weekly_use`, in weeks. With no use, cover is infinite and the report says "no recent use".
- An item is low when `stock < min_stock_packs` or `cover < W` (default 2; change with `--weeks W`).
- Stock 0 on a low item prints as `OUT` and goes first. The rest go by cover, smallest first, with "no recent use" last.
- When a size is OUT and the next size up or down has stock and more than 8 weeks of cover, the line adds `Size 2 has plenty (12 weeks).`

Message codes: `HYG001` gift cut by stock or none in stock; `HYG002` household inside the wait window; `HYG003` unknown item or size; `HYG004` bad household code (`H-` and 3 to 6 digits); `HYG005` bad quantity; `HYG006` bad limits file; `HYG007` gift cut by the per-visit limit; `HYG008` adjust without a reason.

## Privacy

The tool stores no name, age, address, or number of children. A household code such as `H-0042` is the only link. The tool does not decide who is eligible.

## Design notes

- `src/inventory.rs` holds the rules (receive, adjust, give, low stock). `src/cli.rs` only parses arguments and prints. Tests call the rules directly.
- `src/store.rs` keeps stock moves and visits in one plain text file, one record per line, tab-separated. Stock is never stored; it is always the sum of the moves, so it cannot drift from the history.
- `src/json.rs` is a small JSON reader for `catalog.json`; `src/catalog.rs` has a small CSV reader for `limits.csv`. This keeps the crate free of dependencies.
- The sample `catalog.json` and `limits.csv` in `samples/` are built into the binary; `--data DIR` reads other files.
- Dates are `YYYY-MM-DD`. `--today` makes every report repeatable.
- Golden files: `golden/` holds 5 cases. Each case is a list of commands, the output of the original Python tool for them, and its CSV export. `tests/golden.rs` runs the port on the same commands and compares line by line. `golden/make_golden.py` makes the files again from the original.

## Differences from the original

- Store: the original uses an SQLite file through Python's `sqlite3`. The Rust standard library has no SQLite, so the port uses a plain text store file. The option `--db FILE` and its default `hygiene.db` are the same, but the two tools cannot read each other's files. The port stops with exit 2 when the file is not its own.
- Default date: with no `--today`, the original uses the local date; the port uses the UTC date, because the standard library has no time zone data.
- Date text: the original accepts all ISO forms that Python's `date.fromisoformat` accepts (for example `20260601`). The port accepts only `YYYY-MM-DD`.
- Command line: the original uses `argparse`. The port gives the same exit code (2) for usage errors, but the usage text is shorter, and it does not accept shortened option names such as `--qt`.
- Missing or broken data files: the original stops with a Python traceback (exit 1) when `catalog.json` or `limits.csv` is missing, or `catalog.json` is not valid JSON. The port prints `error: ...` and exits 2.
- Digits: the original accepts any Unicode digit in quantities and household codes; the port accepts ASCII digits 0 to 9 only.
- The original's test that reads the SQLite schema for personal columns does not apply; the store record layout is fixed in `src/store.rs`.
- No HTML, SVG, or web output exists in the original, so nothing else is left out. All commands are ported.

## Limits

- Expiry tracking, purchasing, eligibility checks, and any web page are out of scope.
- A day is the smallest time unit; there is no time of day.
- The wait window looks at the household's last visit for the same item and size only.
- One unit per item (pack).
- The store file is for one user at a time. There is no file lock.

All data is synthetic. Household codes, counts, and dates in the demo and the golden files are made up.

## License

MIT, see `LICENSE`.
