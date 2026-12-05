# Golden files

Each folder is one case. All data is synthetic.

- `commands.txt`: one command per line, the arguments after the program name. `{case}` is this folder and `{out}` is a temporary export folder.
- `expected.txt`: the output of the original Python tool `hygiene-bank-inventory` for these commands, run against one fresh database per case. Each command shows `$ command`, the standard output, `[stderr]` lines, and `[exit] code`. A `HYG` error line is kept as it is; any other error text (an argparse usage message) is shown as `[stderr] usage error`.
- `export/`: the CSV files that the original wrote with `export --out {out}`.

| Case | What it covers |
|---|---|
| clean | Full stock, gifts inside the limits, "Nothing is low.", export with no low rows |
| defects | Planted defects: HYG001 to HYG008, OUT and LOW rows, plenty hint, an override |
| edges | Wait window day 13 and 14, use window day 27 and 28, cover of exactly 8 weeks, case and spaces in names, usage errors |
| custom-data | `--data` folder: an item with no limit row, a 30-day window, and 11 limits files, 10 of them bad (HYG006) |
| demo | The demo of the original |

The files were made on the build machine with the original repository (Python 3.14):

```
python golden/make_golden.py PATH_TO_ORIGINAL_REPO
```
