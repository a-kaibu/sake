"""Windows Server 2025 の実機だけで、測定済みの機種差を行単位で照合する。"""

from difflib import unified_diff
from pathlib import Path
import re
import sys


# 同じ Windows が、機械の状態で二通りに答えるゲスト。元の記録と、もう一通りの記録 (差分のファイル) のどちらかに、全ての行が揃うことを求める。
# sake はいつも元の記録とだけ比べる。
TWO_WAYS = {
    # スレッド一つに対する DLL の通知の順。
    "dll",
    # 成功した GetTextExtentPointW の最後のエラー。前のプロセスが機械のフォントの幅を読んであると、0 にせず元の値を残す (2026-12-23 の
    # 01:42Z の run では MS ゴシックの五つの面の全てが残り、同じゲストの 02:02Z の run では全てが 0。自分だけのメモリのフォントはいつも 0)。
    "textspan",
    # 初めの GetDesignGlyphMetrics の最後のエラー。フォントのサービスが書体を読んであると、二度目と同じように元の値を残す (同じ日の 02:02Z)。
    "dwfirstface",
    # 音量を変え、読む関数が成功したときの最後のエラー。変えるものの全てで揃って、0 か元の値 (同じ日の 02:20Z)。
    "waveinfo",
}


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
    if name == "loadpairs":
        # dinput8.dll の後に読む wtsapi32.dll (行の終わり) は、初期化が探すものの有無で、2 か元の値が残る。
        actual = [re.sub(r"^(dinput8\.dll= .* )4d2$", r"\g<1>2", line) for line in actual]
    return list(unified_diff(rows(golden), actual, f"guest/{name}.golden", f"windows-2025/{name}", n=0, lineterm=""))


def check(profile, golden, native):
    expected = profile.read_text(encoding="ascii").splitlines()
    recorded, observed = golden.read_bytes(), native.read_bytes()
    actual = difference(golden.stem, recorded, observed)
    if golden.stem in TWO_WAYS and observed == recorded:
        return True
    if actual != expected:
        for line in unified_diff(expected, actual, str(profile), str(native), lineterm=""):
            print(line, file=sys.stderr)
        return False
    return True


if __name__ == "__main__":
    sys.exit(0 if check(*map(Path, sys.argv[1:])) else 1)
