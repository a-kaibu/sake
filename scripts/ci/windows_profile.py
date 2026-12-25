"""Windows Server 2025 の実機だけで、測定済みの機種差を行単位で照合する。"""

from difflib import unified_diff
from pathlib import Path
import re
import sys


def rows(data):
    if not data.endswith(b"\r\n") or b"\n" in data.replace(b"\r\n", b""):
        raise ValueError("実機記録の改行は CRLF")
    # ゲストはコードページのバイトをそのまま書く (guest/editchild.golden の 932 の文字)。1 バイトを 1 字に写し、どのバイトも比べる。
    return data.decode("latin-1").removesuffix("\r\n").split("\r\n")


def difference(name, golden, native):
    actual = rows(native)
    if name == "ddver":
        # GetScanLine は垂直帰線中に DDERR_VERTICALBLANKINPROGRESS を返す。
        actual = [re.sub(r"^(dd[24]-scanline=)0x88760219$", r"\g<1>0x00000000", line) for line in actual]
    if name == "ddenum":
        # ddver と同じ GetScanLine。垂直帰線中の戻り値だけを DD_OK と同じに扱う。
        actual = ["scanline=0x00000000" if line == "scanline=0x88760219" else line for line in actual]
    return list(unified_diff(rows(golden), actual, f"guest/{name}.golden", f"windows-2025/{name}", n=0, lineterm=""))


def check(profile, golden, native):
    expected = profile.read_text(encoding="ascii").splitlines()
    recorded, observed = golden.read_bytes(), native.read_bytes()
    actual = difference(golden.stem, recorded, observed)
    # スレッド一つに対する DLL の通知順は実測で二通り。元の記録も認める。
    if golden.stem == "dll" and observed == recorded:
        return True
    if actual != expected:
        for line in unified_diff(expected, actual, str(profile), str(native), lineterm=""):
            print(line, file=sys.stderr)
        return False
    return True


if __name__ == "__main__":
    sys.exit(0 if check(*map(Path, sys.argv[1:])) else 1)
