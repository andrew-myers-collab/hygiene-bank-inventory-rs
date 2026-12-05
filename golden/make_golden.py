"""Run the original Python tool on each golden case and write the expected files.

Usage: python golden/make_golden.py PATH_TO_ORIGINAL_REPO

Each case folder holds commands.txt: one command per line, the arguments after the
program name. The script runs each line against one fresh database per case and writes
expected.txt (stdout, stderr summary, exit code). Export files go to export/.
"""
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent


def stderr_summary(text):
    """Keep HYG lines as they are; any other error text is a usage error."""
    lines = [ln for ln in text.splitlines() if ln.strip()]
    if not lines:
        return []
    if lines[0].startswith("HYG"):
        return ["[stderr] " + ln for ln in lines]
    return ["[stderr] usage error"]


def run_case(original, case):
    commands = [ln for ln in (case / "commands.txt").read_text(encoding="utf-8").splitlines()
                if ln.strip() and not ln.startswith("#")]
    out_lines = []
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", PYTHONIOENCODING="utf-8")
    with tempfile.TemporaryDirectory() as tmp:
        db = str(Path(tmp) / "t.db")
        out = str(Path(tmp) / "out")
        for line in commands:
            argv = [a.replace("{case}", str(case)).replace("{out}", out) for a in shlex.split(line)]
            proc = subprocess.run([sys.executable, "-m", "hygiene", "--db", db] + argv,
                                  cwd=original, env=env, capture_output=True, text=True)
            stdout = proc.stdout.replace(out, "{out}").replace(db, "{db}")
            out_lines.append("$ " + line)
            out_lines += stdout.splitlines()
            out_lines += stderr_summary(proc.stderr)
            out_lines.append(f"[exit] {proc.returncode}")
        export = case / "export"
        if export.exists():
            shutil.rmtree(export)
        if Path(out).exists():
            shutil.copytree(out, export)
    (case / "expected.txt").write_text("\n".join(out_lines) + "\n", encoding="utf-8", newline="\n")


def main():
    original = Path(sys.argv[1]).resolve()
    for case in sorted(p for p in HERE.iterdir() if (p / "commands.txt").exists()):
        run_case(original, case)
        print("wrote", case.name)


if __name__ == "__main__":
    main()
