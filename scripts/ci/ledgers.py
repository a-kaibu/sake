"""どの PR も足す台帳を、名前の順に並べ、項目ごとに合流させる。

末尾に足す台帳は、別の項目を足しただけの PR どうしが必ず衝突する (2026-12-21、開いていた PR 20 本のうち 15 本が main と
衝突し、衝突の多い順に apis.toml 12 本、user32.def・measured/user32.md・measured/kernel32.md が 11 本ずつだった)。名前の順なら
足す場所が散り、同じ場所に足しても merge が項目ごとに両方を残す。

  ledgers.py sort                              台帳を正しい並びに書き直す
  ledgers.py check                             正しい並びでなければ落ちる (CI の lint)
  ledgers.py attributes                        merge に任せるファイルを git の attributes の形で出す
  ledgers.py merge <元> <手元> <相手> <道筋>   git の合流の台本 (scripts/ci/merge-main.sh が使う)。手元のファイルへ書く。
                                               同じ項目を両方が違う形に変えたときだけ、その項目に印を残して落ちる。
"""

from fnmatch import fnmatch
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]


def value(name):
    """TOML の項目の欄 `name` の値。"""
    pattern = re.compile(rf'(?m)^{name} = "(.*)"$')
    return lambda block: pattern.search(block)[1]


def api_key(block):
    return f"{value('module')(block)}!{value('name')(block)}"


def split_blocks(text, mark):
    """`mark` で始まる行ごとの項目。空行を挟んで `mark` の直前にある注釈の行は、次の項目に付ける。"""
    parts = re.split(rf"(?m)^(?={re.escape(mark)})", text)
    for at in range(1, len(parts) - 1):
        found = re.search(r"\n\n((?:#.*\n)+)\Z", parts[at])
        if found:
            parts[at], parts[at + 1] = parts[at][:found.start(1)], found[1] + parts[at + 1]
    return parts[0], [part.strip("\n") + "\n" for part in parts[1:]]


class Blocks:
    """空行で区切った複数行の項目 (TOML の表の並びか、Markdown の節)。"""

    def __init__(self, mark, key, ordered=True):
        self.mark, self.key, self.ordered = mark, key, ordered

    def read(self, text):
        head, blocks = split_blocks(text, self.mark)
        return head, [(self.key(block), block) for block in blocks]

    def write(self, head, blocks):
        return (head.rstrip("\n") + "\n\n" if head.strip() else "") + "\n".join(blocks)


class Lines:
    """一行に一つの項目。初めの `skip` 行は見出し。"""

    def __init__(self, key, skip=0, ordered=True):
        self.key, self.skip, self.ordered = key, skip, ordered

    def read(self, text):
        lines = text.splitlines(keepends=True)
        return "".join(lines[:self.skip]), [(self.key(line), line.strip() + "\n") for line in lines[self.skip:] if line.strip()]

    def write(self, head, blocks):
        return head + "".join(blocks)


class Items:
    """空行の次の、字下げの無い行から始まる Rust の項目 (証明の関数)。初めの説明と use の段落は見出し (両方が違う use に変えたら、
    二つとも残さずに行ごとに合流させる)。並べ替えない。"""

    ordered = False

    def read(self, text):
        head, *items = re.split(r"\n\n+(?=\S)", text.strip("\n"))
        while items and re.match(r"(?:pub(?:\(\w+\))? )?use ", items[0]):
            head += "\n\n" + items.pop(0)
        return head, [(self.key(item), item) for item in items]

    def key(self, item):
        found = re.search(r"(?m)^(?:pub(?:\(\w+\))? )?(?:const )?fn (\w+)", item)
        return found[1] if found else item

    def write(self, head, items):
        return "\n\n".join([head, *items]) + "\n"


class Table:
    """Rust の表 (`mark` の行から `];` まで) の、4 文字下げの項目。表の後ろは最後の項目として持つ。並べ替えない。"""

    ordered = False

    def __init__(self, mark, key):
        self.mark, self.key = mark, key

    def read(self, text):
        head, mark, rest = text.partition(self.mark)
        table, end, tail = rest.partition("\n];\n")
        if not end:
            raise ValueError(f"表が無い: {self.mark.strip()}")
        rows = [row for row in re.split(r"(?m)^(?=    [^ }])", table + "\n") if row]
        return head + mark, [*((self.key(row), row) for row in rows), ("];", end[1:] + tail)]

    def write(self, head, rows):
        return head + "".join(rows)


class Rows:
    """DLL の一覧のように、一行に一つの項目を並べた Rust の源。普段の行ごとの合流に加えて、両方が同じ所に行を足しただけなら、相手 (main) の行の後に
    手元の行を並べて両方を残す。元の行を書き換えた所の衝突は残す。項目が二度あるか足りなければ、コンパイラが見つける。"""

    ordered = False


def rule_key(row):
    found = re.search(r'\bid: "([^"]+)"', row)
    return found[1] if found else row.strip()


# 道筋の形 -> 読み方。guests.toml (Windows の実機で動かす順) と libraries.txt (link に渡す順) の並びは意味を持つので、並べ替えず、足した所に入れる。
LEDGERS = {
    "docs/apis.toml": Blocks("[[api]]", api_key),
    "docs/win16-apis.toml": Blocks("[[api]]", api_key),
    "docs/api-evidence.toml": Blocks("[[check]]", lambda block: block),
    "docs/measured/*.md": Blocks("## ", lambda block: block.split("\n", 1)[0]),
    "docs/proofs.tsv": Lines(lambda line: line.split("\t")[0]),
    "docs/tests.txt": Lines(lambda line: line.strip()),
    "docs/tests-arm64.txt": Lines(lambda line: line.strip()),
    "crates/**/proofs.rs": Items(),
    "crates/sake-lint/src/rules.rs": Table("pub const RULES: &[Rule] = &[\n", rule_key),
    "guest/guests.toml": Blocks("[[guest]]", value("name"), ordered=False),
    "crates/sake/src/win/mod.rs": Rows(),
    "crates/sake/src/win/api.rs": Rows(),
    "crates/sake/src/win/procs/mod.rs": Rows(),
    "crates/sake/src/win/companions.rs": Rows(),
    "crates/sake/src/win/companions/left.rs": Rows(),
    "crates/sake/src/win/ole32/com.rs": Rows(),
    "crates/sake-lint/src/lib.rs": Rows(),
    "guest/libraries.txt": Lines(lambda line: line.strip(), skip=1, ordered=False),
}
# Windows の DLL の取り込みライブラリの元。書き出す DLL を作る .def (並びが書き出しの番号になる) は入れない。
IMPORTS = ("advapi32", "comctl32", "comdlg32", "crypt32", "d3d11", "ddraw", "dnsapi", "dsound", "dxgi", "gdi32", "hid", "imagehlp", "imm32", "kernel32",
           "mpr", "msdmo", "ole32", "psapi", "rpcrt4", "shell32", "shlwapi", "user32", "version", "winhttp", "winmm", "ws2_32")
LEDGERS.update({f"guest/{dll}.def": Lines(lambda line: re.split(r"[@\s]", line.strip())[0], skip=2) for dll in IMPORTS})


def kind_of(path):
    return next(kind for pattern, kind in LEDGERS.items() if fnmatch(path, pattern))


def entries(kind, text, path):
    head, rows = kind.read(text)
    table = {}
    for key, block in rows:
        # 中身まで同じ二つは一つにする。違えばどちらが正しいか決められない。
        if table.setdefault(key, block) != block:
            raise ValueError(f"{path}: 同じ項目が違う中身で二つある: {key[:80]}")
    return head, table


def arranged(kind, head, table):
    return kind.write(head, [table[key] for key in (sorted(table) if kind.ordered else table)])


def three_way(base, ours, theirs):
    """片方だけが変えたならその値。両方が違う形に変えたら、行ごとの合流 (印が残れば二つ目が False)。"""
    if ours == theirs or theirs == base:
        return ours, True
    if ours == base:
        return theirs, True
    return by_lines(base, ours, theirs)


def by_lines(base, ours, theirs, *options):
    """git の行ごとの合流 (本文, 印が残っていないか)。"""
    with tempfile.TemporaryDirectory() as scratch:
        files = []
        for name, text in (("ours", ours), ("base", base), ("theirs", theirs)):
            files.append(Path(scratch) / name)
            files[-1].write_text(text or "", encoding="utf-8")
        done = subprocess.run(["git", "merge-file", "-p", *options, "-L", "ours", "-L", "base", "-L", "theirs", *map(str, files)],
                              stdout=subprocess.PIPE, check=False)
    return done.stdout.decode("utf-8"), done.returncode == 0


ADDED_BY_BOTH = re.compile(r"^<{7} ours\n(.*?)^\|{7} base\n={7}\n(.*?)^>{7} theirs\n", re.M | re.S)


def rows_of_both(base, ours, theirs):
    """[`Rows`] の三者の合流。"""
    text, _ = by_lines(base, ours, theirs, "--diff3")
    text = ADDED_BY_BOTH.sub(lambda match: match[2] + match[1], text)
    if "\n||||||| base\n" in f"\n{text}":
        return by_lines(base, ours, theirs)
    return text, True


def merged(path, base, ours, theirs):
    """項目ごとの三者の合流。(本文, 印が残っていないか)。"""
    kind = kind_of(path)
    if isinstance(kind, Rows):
        return rows_of_both(base, ours, theirs)
    (base_head, base), (our_head, ours), (their_head, theirs) = (entries(kind, text, path) for text in (base, ours, theirs))
    head, clean = three_way(base_head, our_head, their_head)
    # 相手 (main) の並びをそのまま使い、手元だけにある項目を、手元での直前の項目と、その後に相手が足した項目の後へ入れる。手元の並びを
    # 使うと、取り込みを重ねるうちに他の枝の項目が動く。
    keys = list(theirs)
    at = 0
    for key in ours:
        if key in theirs:
            at = keys.index(key) + 1
            continue
        while at < len(keys) and keys[at] not in ours:
            at += 1
        keys.insert(at, key)
        at += 1
    out = {}
    for key in keys:
        text, fine = three_way(base.get(key), ours.get(key), theirs.get(key))
        clean = clean and fine
        if text is not None:
            out[key] = text
    return arranged(kind, head, out), clean


def files():
    """並びを決めている台帳。"""
    return sorted((path.relative_to(ROOT).as_posix(), path) for pattern, kind in LEDGERS.items() if kind.ordered for path in ROOT.glob(pattern))


def main(args):
    if args == ["attributes"]:
        print("\n".join(f"/{pattern} merge=sake-ledger" for pattern in LEDGERS))
    elif len(args) == 5 and args[0] == "merge":
        base, ours, theirs = (Path(name).read_text(encoding="utf-8") for name in args[1:4])
        text, clean = merged(args[4], base, ours, theirs)
        Path(args[2]).write_text(text, encoding="utf-8", newline="\n")
        return 0 if clean else 1
    elif args in (["sort"], ["check"]):
        wrong = []
        for name, path in files():
            text = path.read_text(encoding="utf-8")
            kind = kind_of(name)
            fixed = arranged(kind, *entries(kind, text, name))
            if fixed != text:
                wrong.append(name)
                if args == ["sort"]:
                    path.write_text(fixed, encoding="utf-8", newline="\n")
        if args == ["check"] and wrong:
            raise ValueError(f"台帳が名前の順でない (python3 scripts/ci/ledgers.py sort で直る): {wrong}")
        print(f"台帳 {len(files())} 個は名前の順" if args == ["check"] else f"並べ直した台帳: {wrong}")
    else:
        raise ValueError(__doc__)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (OSError, ValueError) as error:
        sys.exit(f"FAILED    {error}")
