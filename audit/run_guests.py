#!/usr/bin/env python3
"""Windows 実機でゲストを guests.toml の順に動かし、guest/<名前>.golden と比べる (棚卸しの一度きりの道具)。

使い方 (リポジトリの根で): python audit/run_guests.py <ゲストの exe のあるディレクトリ> <結果のディレクトリ>
ゲストは `cargo run -p sake-testkit --bin sake-guest -- <dir>` で作る。検査ゲスト (audit/probes) も同じ
ディレクトリにあれば動かして出力を残す。
"""
import difflib, pathlib, shutil, subprocess, sys, tempfile

def main():
    bin_dir = pathlib.Path(sys.argv[1]).resolve()
    out = pathlib.Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    if len(sys.argv) > 4 and sys.argv[4] == "probes-only":
        listing = ""
    else:
        listing = subprocess.run(["cargo", "run", "-q", "--locked", "-p", "sake-testkit", "--bin", "sake-guest", "--", "--list"],
                                 check=True, capture_output=True, text=True, encoding="utf-8").stdout
    summary = []
    for row in listing.splitlines():
        name, file, exit_code, _codepage, _stderr = row.split("\t")
        exe = bin_dir / file
        if file != f"{name}.exe":
            shutil.copyfile(bin_dir / f"{name}.exe", exe)
        golden = pathlib.Path("guest") / f"{name}.golden"
        if name == "rawread":
            got = b""
            for mode in "btwc":
                with tempfile.TemporaryDirectory() as scratch:
                    got += subprocess.run([exe, mode], cwd=scratch, capture_output=True, timeout=10).stdout
            code = "-"
            err = b""
        else:
            try:
                r = subprocess.run([exe], cwd=bin_dir, capture_output=True, timeout=120)
                got, err, code = r.stdout, r.stderr, str(r.returncode & 0xFFFFFFFF)
            except subprocess.TimeoutExpired:
                got, err, code = b"", b"", "timeout"
        (out / f"{name}.txt").write_bytes(got)
        problems = []
        want = golden.read_bytes()
        if got != want:
            diff = difflib.unified_diff(want.decode("latin-1").splitlines(), got.decode("latin-1").splitlines(),
                                        f"golden/{name}", f"808/{name}", lineterm="", n=0)
            problems.append("\n".join(list(diff)[:80]))
        stderr_golden = pathlib.Path("guest") / f"{name}.stderr"
        if stderr_golden.exists() and err != stderr_golden.read_bytes():
            problems.append(f"stderr differs: {err[:300]!r}")
        if code not in ("-", exit_code):
            problems.append(f"exit {code} (want {exit_code})")
        status = "ok" if not problems else "DIFF"
        summary.append(f"{status}\t{name}")
        print(status, name, flush=True)
        if problems:
            (out / f"{name}.diff").write_text("\n".join(problems), encoding="utf-8")
    for probe in sys.argv[3].split(",") if len(sys.argv) > 3 else ("fold", "msgq", "muldiv2"):
        exe = bin_dir / f"{probe}.exe"
        if exe.exists():
            with tempfile.TemporaryDirectory() as scratch:
                r = subprocess.run([exe], cwd=scratch, capture_output=True, timeout=600)
            (out / f"probe-{probe}.txt").write_bytes(r.stdout)
            summary.append(f"probe\t{probe}\texit={r.returncode & 0xFFFFFFFF}")
    (out / "summary.tsv").write_text("\n".join(summary) + "\n", encoding="utf-8")

if __name__ == "__main__":
    main()
