"""PR の変更から、走らせる検査を選ぶ (こた 2026-12-22「リンター、テスト、win も変更したとこだけでいい」)。

全ての検査は毎朝 (.github/workflows/nightly.yml) main で走る。PR と main の push は、変えた所に関わる検査だけを走らせる。

- どの試験 (nextest) とどの証明 (Kani) がどの関数を通るかの表は、毎朝の run が実際に走らせて作る (test_map.py と kani.py --map)。
  ここでは、変えた行を囲む関数を挙げ、その関数を通るものを選ぶ。
- 関数の外の変更は、足しただけなら今ある試験の通る道を変えないので選ばない。消した・書き換えたなら、そのファイルの関数を通る
  ものを全て選ぶ。ファイルの関数を通るものが無い (定数の表など) なら、同じディレクトリに広げる。
- 一つの変更を通る試験が SAMPLE 件より多ければ、通る関数の少ないものから多いものまで等間隔に SAMPLE 件を選ぶ。どの試験も通る関数
  (実行ファイルの読み込みなど) を壊せば多くの試験が落ちるので、標本で分かる。残りは毎朝の全件が確かめる。証明も同じに選ぶ
  (メモリを読む関数のような共通の関数を、証明のほとんどが通る)。試験の binary (証明なら crate) は一つ増えるごとに作る時間が
  かかるので、もう作ることに決まったものの中から先に選ぶ。
- この変更が足した試験・証明はいつも走らせる。表を作った後に main へ入った試験・証明は、足した PR が走らせているので、変えた
  ファイルの単体試験は全て、残りは製品かゲストを変えたときに一つの組として SAMPLE 件まで選ぶ。
- 全ての試験に効くもの (Cargo.toml・試験を走らせる仕掛け) を変えたら、全ての試験を一つの組として SAMPLE 件まで選ぶ。crate や
  依存を足しただけの Cargo.toml と Cargo.lock は、今ある crate の作り方を変えないので選ばない (only_adds)。
- 表が無いか、Rust の版を変えたら、全てを走らせる。
- Node のホストの試験は wasm32 の製品のビルドが別に要るので、Node のホストを変えたときと毎朝だけ走らせる。
"""

import gzip
import itertools
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]
TESTS = "docs/tests.txt"
PROOFS = "docs/proofs.tsv"
# 毎朝の run が作る表。
TEST_MAP = "target/maps/tests.json.gz"
KANI_MAP = "target/maps/proofs.json.gz"
GUESTS = "guest/guests.toml"
CI = ".github/workflows/ci.yml"

FN = re.compile(r'^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?(?:extern\s+"[^"]*"\s+)?fn\s+(\w+)')
# 一行で閉じる match の腕。足しただけなら、他の腕を通る試験の道は変わらない。
ARM = re.compile(r"^\s*[^=]+ => .*,$")
# 変えても動きの変わらない行。
IDLE = re.compile(r"^\s*(?://.*|#!?\[.*\]|(?:pub(?:\([^)]*\))?\s+)?mod \w+;|[\s{}()\[\],;]*)$")

# 変えたら全ての検査を走らせるもの。
TOOLCHAIN = r"^rust-toolchain\.toml$"
# 取り出したファイルのバイトが Windows でだけ変わりうるもの。Windows のジョブが全てを確かめる。
CHECKOUT = r"^\.gitattributes$"
# 全ての試験と証明に効くもの (ビルドの設定、試験を走らせる仕掛け)。標本を走らせる。選び方だけを変えても製品と試験の結果は
# 変わらないので、このファイルは入れない (選び方は test_affected.py が確かめる)。
BUILD = r"^Cargo\.(?:toml|lock)$"
RUNNER = r"^(?:\.config/nextest\.toml|scripts/ci/test\.sh)$"
# 変えたら、全てのゲストの試験に関わるもの。
GUEST_TOOLS = re.compile(r"^crates/sake-(?:guestbuild/|testkit/build\.rs$)")
# 変えたら、Linux のゲストを動かす試験の全て (LINUX_TESTS の binary) に関わるもの。
LINUX_GUESTS = re.compile(r"^guest/linux/")
LINUX_TESTS = ("sake-linux::native", "sake-linux::files", "sake-linux::arm64", "sake-linux::run", "sake-cli::linux")
# 製品かゲストの、試験と証明の結果を変えうるもの。
PRODUCT = re.compile(r"^(?:crates/(?!sake-lint/)[^/]+/(?:src/|build/|build\.rs$|Cargo\.toml$)|guest/)")
# 一つの変更を通る試験・証明のうち、走らせる数の上限。
SAMPLE = 8
# 実機の一つのゲストは一秒もかからず、作り直しも要らないので、多めに選ぶ。
NATIVE_SAMPLE = 32
# Node のホスト。その crate の試験は、どの実行ファイルのものも Wasm にしたコードを動かすので、表に関数が載らない。
NODE = re.compile(r"^(?:crates/sake-node/|node/)")
NODE_TESTS = "sake-node"


def git(*args, root=ROOT):
    return subprocess.run(["git", *args], cwd=root, check=True, capture_output=True, text=True, encoding="utf-8", errors="replace").stdout


# ---- 関数の名前 (Rust の v0 の名前の飾り) ----

BASE62 = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"


def require(condition, text):
    if not condition:
        raise ValueError(f"{text}: 名前の飾りが読めない")


class Mangled:
    """v0 の飾りの名前から、crate・モジュール・関数の名前を読む (https://doc.rust-lang.org/rustc/symbol-mangling/v0.html)。"""

    def __init__(self, text):
        self.text, self.at = text, 0

    def peek(self):
        return self.text[self.at]

    def take(self, wanted=None):
        char = self.text[self.at]
        if wanted is not None and char != wanted:
            raise ValueError(f"{self.text}: {self.at} 文字目が {wanted} でない")
        self.at += 1
        return char

    def base62(self):
        end = self.text.index("_", self.at)
        digits, self.at = self.text[self.at:end], end + 1
        value = 0
        for digit in digits:
            value = value * 62 + BASE62.index(digit)
        return value + 1 if digits else 0

    def disambiguator(self):
        if self.peek() == "s":
            self.at += 1
            self.base62()

    def identifier(self):
        self.disambiguator()
        if self.peek() == "u":
            self.at += 1
        digits = re.match(r"0|[1-9][0-9]*", self.text[self.at:])
        if not digits:
            raise ValueError(f"{self.text}: 名前の長さが無い")
        self.at += len(digits[0])
        if self.text[self.at:self.at + 1] == "_":
            self.at += 1
        start, self.at = self.at, self.at + int(digits[0])
        return self.text[start:self.at]

    def path(self):
        """道筋の部品 (種類, 名前) の一覧。"""
        kind = self.take()
        if kind == "C":
            return [("C", self.identifier())]
        if kind == "N":
            space = self.take()
            inner = self.path()
            return [*inner, (space, self.identifier())]
        if kind in "MX":
            self.disambiguator()
            owner = self.path()
            self.type()
            if kind == "X":
                self.path()
            return owner
        if kind == "Y":
            self.type()
            return self.path()
        if kind == "I":
            inner = self.path()
            while self.peek() != "E":
                self.generic()
            self.at += 1
            return inner
        if kind == "B":
            # 前に書いた道筋への戻り参照。
            target, back = self.base62(), self.at
            require(target < back, self.text)
            self.at = target
            found = self.path() if self.peek() in "CNMXYIB" else []
            self.at = back
            return found
        raise ValueError(f"{self.text}: 知らない道筋 {kind}")

    def generic(self):
        if self.peek() == "L":
            self.at += 1
            self.base62()
        elif self.peek() == "K":
            self.at += 1
            self.constant()
        else:
            self.type()

    def constant(self):
        kind = self.take()
        if kind == "B":
            self.base62()
        elif kind != "p":
            self.base62()

    def type(self):
        kind = self.peek()
        if kind.islower():
            self.at += 1
        elif kind in "CNMXYIB":
            self.path()
        elif kind in "RQ":
            self.at += 1
            if self.peek() == "L":
                self.at += 1
                self.base62()
            self.type()
        elif kind in "POS":
            self.at += 1
            self.type()
        elif kind == "A":
            self.at += 1
            self.type()
            self.constant()
        elif kind == "T":
            self.at += 1
            while self.peek() != "E":
                self.type()
            self.at += 1
        elif kind == "F":
            self.at += 1
            self.binder()
            if self.peek() == "U":
                self.at += 1
            if self.peek() == "K":
                self.at += 1
                if self.peek() == "C":
                    self.at += 1
                else:
                    self.identifier()
            while self.peek() != "E":
                self.type()
            self.at += 1
            self.type()
        elif kind == "D":
            self.at += 1
            self.binder()
            while self.peek() != "E":
                self.path()
                while self.peek() == "p":
                    self.at += 1
                    self.identifier()
                    self.type()
            self.at += 1
            self.take("L")
            self.base62()
        else:
            raise ValueError(f"{self.text}: 知らない型 {kind}")

    def binder(self):
        if self.peek() == "G":
            self.at += 1
            self.base62()


def function_of(mangled):
    """飾りの名前から (crate, モジュールの並び, 関数)。関数でないか読めなければ None。"""
    if not mangled.startswith("_R"):
        return None
    try:
        parts = Mangled(mangled[2:]).path()
    except (ValueError, IndexError):
        return None
    if not parts or parts[0][0] != "C":
        return None
    modules, function = [], None
    for space, name in parts[1:]:
        if space == "v" and name:
            function = name
        elif space == "t" and function is None:
            modules.append(name)
    return (parts[0][1], tuple(modules), function) if function else None


class Sources:
    """crate とモジュールの並びから、リポジトリのファイルを引く。"""

    def __init__(self, root=ROOT):
        self.root = root
        self.crates = {path.parent.parent.name.replace("-", "_"): path.parent for path in sorted(root.glob("crates/*/src/lib.rs"))}
        self.known = {}

    def file(self, crate, modules):
        key = (crate, modules)
        if key not in self.known:
            self.known[key] = self.find(crate, modules)
        return self.known[key]

    def find(self, crate, modules):
        src = self.crates.get(crate)
        if src is None:
            return None
        for count in range(len(modules), 0, -1):
            base = src.joinpath(*modules[:count])
            for path in (base.with_name(base.name + ".rs"), base / "mod.rs"):
                if path.is_file():
                    return path.relative_to(self.root).as_posix()
        return (src / "lib.rs").relative_to(self.root).as_posix()

    def key(self, mangled):
        """表の関数の名前 (`ファイル|関数`)。このリポジトリの crate の関数でなければ None。"""
        found = function_of(mangled)
        file = self.file(found[0], found[1]) if found else None
        return f"{file}|{found[2]}" if file else None


# ---- 表 ----

def write_map(path, reached, commit):
    """名前 -> 通った関数の集まり の表を書く。"""
    functions = sorted(set().union(*reached.values())) if reached else []
    index = {name: at for at, name in enumerate(functions)}
    table = {"commit": commit, "functions": functions, "reached": {name: sorted(index[key] for key in keys) for name, keys in sorted(reached.items())}}
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    with gzip.open(path, "wt", encoding="utf-8") as out:
        json.dump(table, out, separators=(",", ":"))


def read_map(path):
    """名前 -> 通った関数の集まり。無ければ None。"""
    if not Path(path).is_file():
        return None
    with gzip.open(path, "rt", encoding="utf-8") as text:
        table = json.load(text)
    return {name: {table["functions"][at] for at in keys} for name, keys in table["reached"].items()}


# ---- 変更 ----

def functions(text):
    """関数の (名前, 始まりの行, 終わりの行)。行は 1 から。"""
    lines = text.splitlines()
    found = []
    for at, line in enumerate(lines):
        match = FN.match(line)
        if not match:
            continue
        indent, end = match[1], at
        if not (line.count("{") == line.count("}") and line.rstrip().endswith(("}", ";"))):
            while end + 1 < len(lines) and lines[end] != indent + "}" and lines[end] != indent + ");":
                end += 1
        found.append((match[2], at + 1, end + 1))
    return found


def enclosing(found, line):
    """`line` を囲む一番内側の関数の名前。"""
    inside = [row for row in found if row[1] <= line <= row[2]]
    return max(inside, key=lambda row: row[1])[0] if inside else None


def imports(text):
    """`use` の文の行の番号 (複数行の文も)。"""
    found, inside = set(), False
    for at, line in enumerate(text.splitlines(), 1):
        if inside or re.match(r"\s*(?:pub(?:\([^)]*\))?\s+)?use ", line):
            found.add(at)
            inside = not line.rstrip().endswith(";")
    return found


def rust_change(old, new, hunks):
    """(変えた関数の名前, 関数の外を消したか書き換えたか)。hunks は (前の始まり, 前の行数, 後の始まり, 後の行数)。"""
    names, outside = set(), False
    sides = [(text.splitlines(), functions(text), imports(text)) for text in (old, new)]
    for old_at, old_count, new_at, new_count in hunks:
        added = [line for line in sides[1][0][new_at - 1:new_at - 1 + new_count] if not IDLE.match(line)] if new_count else []
        if not old_count and added and all(ARM.match(line) for line in added):
            continue
        for (lines, found, used), start, count, removed in ((sides[0], old_at, old_count, True), (sides[1], new_at, new_count, False)):
            for line in range(start, start + count):
                if line in used or IDLE.match(lines[line - 1]):
                    continue
                name = enclosing(found, line)
                if name:
                    names.add(name)
                elif removed:
                    outside = True
    return names, outside


def grown(old, new):
    """`old` にある全てが `new` に同じまま残っているか。"""
    if isinstance(old, dict) and isinstance(new, dict):
        return all(name in new and grown(value, new[name]) for name, value in old.items())
    return old == new


def only_adds(path, old, new):
    """ワークスペースの Cargo.toml か Cargo.lock の変更が、crate・依存・新しい crate だけの設定を足しただけか。"""
    old, new = tomllib.loads(old), tomllib.loads(new)
    if path == "Cargo.lock":
        def packages(lock):
            return {(row["name"], row["version"], row.get("source")): row for row in lock.pop("package", [])}

        before, after = packages(old), packages(new)

        def kept(key, row):
            now = after.get(key)
            if now is None or key[2]:
                # 外の crate は、依存の並びも同じでなければ、選ばれた機能が変わっている。
                return now == row
            return set(row.get("dependencies", [])) <= set(now.get("dependencies", []))
        return old == new and all(kept(key, row) for key, row in before.items())
    before, after = old.pop("workspace", {}), new.pop("workspace", {})
    if not set(before.pop("members", [])) <= set(after.pop("members", [])) or not grown(before.pop("dependencies", {}), after.pop("dependencies", {})):
        return False
    packages = [{name: profile.pop("package", {}) for name, profile in manifest.get("profile", {}).items()} for manifest in (old, new)]
    return before == after and old == new and grown(*packages)


class Change:
    """BASE との分かれ目から HEAD までの変更。"""

    def __init__(self, base, root=ROOT):
        self.root = root
        self.base = git("merge-base", base, "HEAD", root=root).strip()
        self.files = [name for name in git("diff", "--name-only", "--no-renames", "-z", self.base, "HEAD", root=root).split("\0") if name]
        self.hunks = {}
        path = None
        for line in git("-c", "core.quotePath=false", "diff", "-U0", "--no-renames", "--no-color", "--no-prefix", self.base, "HEAD", root=root).splitlines():
            if line.startswith("diff --git "):
                # `diff --git 名前 名前`: 名前を変えたとは見なさないので、二つは同じ。
                both = line.removeprefix("diff --git ")
                path = both[:len(both) // 2]
            elif match := re.match(r"@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@", line):
                self.hunks.setdefault(path, []).append(tuple(int(part) if part else 1 for part in match.groups()))
        self.before = self.contents()
        # 全てに効くものを変えたかを見るときに数えないファイル。
        self.settled = {path for path in ("Cargo.toml", "Cargo.lock") if path in self.files and self.old(path) and self.new(path) and only_adds(path, self.old(path), self.new(path))}

    def contents(self):
        """変えたファイルの、変える前の中身 (無かったファイルは無い)。"""
        asked = "".join(f"{self.base}:{path}\n" for path in self.files)
        shown = subprocess.run(["git", "cat-file", "--batch"], cwd=self.root, input=asked.encode(), check=True, capture_output=True).stdout
        found, at = {}, 0
        for path in self.files:
            end = shown.index(b"\n", at)
            head = shown[at:end].decode()
            at = end + 1
            if head.endswith(" missing"):
                continue
            size = int(head.rsplit(" ", 1)[1])
            found[path] = shown[at:at + size].decode("utf-8", "replace")
            at += size + 1
        return found

    def old(self, path):
        return self.before.get(path, "") if path in self.files else self.new(path)

    def new(self, path):
        file = self.root / path
        return file.read_text(encoding="utf-8", errors="replace") if file.is_file() else ""

    def rust(self, path):
        return rust_change(self.old(path), self.new(path), self.hunks.get(path, []))

    def added(self, path):
        """足した行 (並び替えは数えない)。"""
        return set(self.new(path).splitlines()) - set(self.old(path).splitlines())


def reaching(table, change):
    """変えた Rust のソースごとの、変えた関数を通る名前の集まりの一覧。"""
    groups = []
    by_function = {}
    for name, keys in table.items():
        for key in keys:
            by_function.setdefault(key, set()).add(name)

    def under(prefix):
        return set().union(*(names for key, names in by_function.items() if key.startswith(prefix)))

    for path in change.files:
        match = re.match(r"(crates/[^/]+/)(?:(src)/|build(?:/|\.rs$)|Cargo\.toml$)", path)
        if not match or path.startswith("crates/sake-lint/"):
            continue
        if not match[2]:
            # ビルドが作る表と、依存の設定は crate のどこにも効く。
            groups.append(under(match[1]))
            continue
        outside = True
        if path.endswith(".rs"):
            names, outside = change.rust(path)
            groups += [by_function.get(f"{path}|{name}", set()) for name in sorted(names)]
        if outside:
            groups.append(under(f"{path}|") or under(path.rpartition("/")[0] + "/"))
    return groups


def sample(groups, table, limit=SAMPLE, chosen=frozenset()):
    """`chosen` に足して、どの組も、全てか `limit` 件以上を含む集まり。通る試験の少ない組から選び、既に選んだものを数えに入れる。

    `limit` 件より多い組は、既に選んだ binary (証明なら crate) のものが足りればその中から選ぶ。
    """
    chosen = set(chosen)
    for group in sorted(groups, key=len):
        wanted = min(limit - len(group & chosen), len(group - chosen))
        built = {name.partition(" ")[0] for name in chosen}
        near = {name for name in group - chosen if name.partition(" ")[0] in built}
        left = sorted(near if len(near) >= wanted else group - chosen, key=lambda name: (len(table.get(name, ())), name))
        if wanted > 0:
            chosen |= {left[at * len(left) // wanted] for at in range(wanted)}
    return chosen


def module_of(path):
    """製品のソース -> その crate の名前とモジュールの道 (`sake win::menu`)。"""
    crate, _, inside = path.removeprefix("crates/").partition("/src/")
    parts = inside.removesuffix(".rs").split("/")
    if parts[-1] in ("lib", "main", "mod"):
        parts.pop()
    return f"{crate} {'::'.join(parts)}".rstrip()


def linked(change, kinds):
    """crate の名前 -> 直に依存するワークスペースの crate の名前 (Cargo.toml の表 `kinds` のもの。機械ごとの表も含む)。"""
    folders = {path.name for path in (change.root / "crates").iterdir()}
    found = {}
    for name in folders:
        manifest = change.root / "crates" / name / "Cargo.toml"
        table = tomllib.loads(manifest.read_text(encoding="utf-8")) if manifest.is_file() else {}
        found[name] = {used for part in (table, *table.get("target", {}).values()) for kind in kinds for used in part.get(kind, {})} & folders
    return found


def dependents(change, tests):
    """変えた製品のソースが結果を変えうる crate の名前: 変えた crate と、それに間接にでも依存するもの。None は全て (ゲストは多くの crate が埋め込む)。

    試験 (`tests`) は、その crate の dev-dependencies からも届く。証明は dev-dependencies を使わない。
    """
    touched = [path.split("/") for path in change.files if PRODUCT.match(path)]
    if any(parts[0] != "crates" for parts in touched):
        return None
    reached = {parts[1] for parts in touched}
    uses = linked(change, ("dependencies", "build-dependencies"))
    while more := {name for name, used in uses.items() if name not in reached and used & reached}:
        reached |= more
    return reached | {name for name, used in linked(change, ("dev-dependencies",)).items() if tests and used & reached}


def unmeasured(change, table, names, tests=True):
    """表に無いものの (変えたファイルに書いたもの, 残りの組)。残りは、変えた製品のソースが届く crate のものだけ。

    表は毎朝作るので、証明を別の crate へ移した日は、その全てが夕方まで表に無い。届かない crate のものも選ぶと、翻訳器だけを変えた PR が、依存しない sake と
    sake-raster の証明を毎回解き、そのために sake を 50 秒かけて作っていた (2026-12-23)。
    """
    missing = names - set(table)
    changed = {module_of(path) for path in change.files if re.match(r"crates/(?!sake-lint/)[^/]+/src/.*\.rs$", path)}
    beside = {name for name in missing if re.sub(r"(?:(?:::| )(?:tests|proofs))*$", "", name.rpartition("::")[0]) in changed}
    near = dependents(change, tests)
    rest = {name for name in missing - beside if near is None or re.split("::| ", name)[0] in near}
    return beside, rest


# ---- 試験 ----

def changed_guests(change):
    """(変えたゲストの名前, 変えたヘッダを読み込むゲストの名前)。"""
    names, headers = set(), set()
    if matches(change, r"^guest/crt/(?!proofs/)"):
        headers.add("crt.h")
    for path in change.files:
        if path == GUESTS:
            old, new = ({row["name"]: row for row in tomllib.loads(text or "guest = []")["guest"]} for text in (change.old(path), change.new(path)))
            names |= {name for name in new if new[name] != old.get(name)}
        elif match := re.match(r"(?:guest|scripts/ci/windows-2025)/([^/]+)$", path):
            if path.endswith(".h"):
                headers.add(match[1])
            elif not path.endswith(".def"):
                names.add(match[1].split(".")[0])
    folder = change.root / "guest"
    includes = {path: set(re.findall(r'#include "([^"]+)"', path.read_text(encoding="utf-8", errors="replace"))) for kind in ("*.c", "*.h", "*.rc") for path in folder.glob(kind)}
    while grown := {path.name for path, used in includes.items() if path.suffix != ".c" and used & headers} - headers:
        headers |= grown
    known = {row["name"] for row in tomllib.loads(change.new(GUESTS))["guest"]}
    return names & known, {path.stem for path, used in includes.items() if used & headers} & known


def binary_of(path):
    """試験のソース -> nextest の binary の名前。"""
    match = re.match(r"crates/([^/]+)/tests/([^/]+?)(?:\.rs|/.*)$", path)
    return f"{match[1]}::{match[2]}" if match else None


def mentions(root, pattern, listed):
    """試験のソースで `pattern` に合った (文字列, binary) -> それを書いた試験の集まり。試験でない所に書いたなら binary の全て。"""
    chosen = {}
    for source in root.glob("crates/*/tests/**/*.rs"):
        path = source.relative_to(root).as_posix()
        text = source.read_text(encoding="utf-8")
        if path.startswith("crates/sake-lint/") or not pattern.search(text):
            continue
        found = functions(text)
        rows = {(match[0], enclosing(found, at)) for at, line in enumerate(text.splitlines(), 1) if not IDLE.match(line) for match in pattern.finditer(line)}
        for binary in binaries_using(root, path):
            for word, name in rows:
                chosen.setdefault((word, binary), set()).update(tests_of(listed, binary, name))
    return chosen


def guest_tests(change, names, listed):
    """ゲストの名前 -> それを動かす試験。"""
    if not names:
        return {}
    either = "|".join(map(re.escape, sorted(names, key=len, reverse=True)))
    found = {name: set() for name in names}
    in_name = re.compile(rf"(?:^|::|_)({either})(?=::|_|$)")
    for row in listed:
        binary, _, test = row.partition(" ")
        for name in {binary.partition("::")[2], *in_name.findall(test)} & names:
            found[name].add(row)
    for (word, binary), tests in mentions(change.root, re.compile(rf'\b(?:{either.upper()})(?:_[A-Z]+)?\b|"(?:{either})"'), listed).items():
        word = word.strip('"').lower()
        # GUEST_GOLDEN のような定数は、ゲストの名前に欄の名前を付けたもの。
        name = word if word in names else word.rpartition("_")[0]
        # ゲストの名前の付いた試験がある binary では、試験でない所 (一覧の定数など) に書いた名前から binary の全てには広げない。
        if name in names and not (tests == tests_of(listed, binary, None) and any(row.startswith(f"{binary} ") for row in found[name])):
            found[name] |= tests
    return found


def binaries_using(root, path):
    """試験のソースの binary。common/ の下は、それを読み込む binary の全て。"""
    if "/tests/common/" not in path:
        return {binary_of(path)}
    stem = Path(path).stem
    crate = path.split("/tests/")[0]
    return {binary_of(file.relative_to(root).as_posix()) for file in (root / crate / "tests").rglob("*.rs")
            if "common" not in file.parent.name and re.search(rf"common/{stem}|mod common|mod {stem};", file.read_text(encoding="utf-8"))}


def tests_of(listed, binary, function):
    """binary の試験のうち `function` という関数のもの。無ければ (試験でない関数・関数の外) binary の全て。"""
    inside = {row for row in listed if row.partition(" ")[0] == binary}
    named = {row for row in inside if function and row.partition(" ")[2].split("::")[-1] == function}
    return named or inside


def node_tests(listed):
    """Node で動かす試験 (NODE_TESTS の crate の試験の全て)。"""
    return {row for row in listed if row.startswith((f"{NODE_TESTS} ", f"{NODE_TESTS}::"))}


def select_tests(change, table):
    """走らせる試験 (docs/tests.txt の行)。None は全て。"""
    listed = {line for line in change.new(TESTS).splitlines() if line.strip() and not line.startswith(("sake-lint ", "sake-lint::"))}
    if table is None or matches(change, TOOLCHAIN):
        return None
    groups = reaching(table, change)
    if matches(change, BUILD) or matches(change, RUNNER):
        groups.append(listed & set(table))
    if any(GUEST_TOOLS.match(path) for path in change.files):
        groups.append({row for row in listed & set(table) if row.startswith("sake::")})
    own, through = changed_guests(change)
    groups.append(set().union(*guest_tests(change, through, listed).values()) & set(table))
    beside, rest = unmeasured(change, table, listed - node_tests(listed))
    groups.append(rest)
    chosen = beside | (change.added(TESTS) & listed)
    chosen |= set().union(*guest_tests(change, own, listed).values())
    # 試験の補助・表・データを変えたら、それを使う binary の試験を一つの組にする。
    wide = []
    for path in change.files:
        if LINUX_GUESTS.match(path):
            chosen |= set().union(*(tests_of(listed, binary, None) for binary in LINUX_TESTS))
        if NODE.match(path):
            chosen |= node_tests(listed)
        if re.match(r"crates/[^/]+/tests/", path) and not path.startswith("crates/sake-lint/"):
            for binary in binaries_using(change.root, path):
                names, outside = change.rust(path) if path.endswith(".rs") else (set(), True)
                inside = tests_of(listed, binary, None)
                named = {name: tests_of(listed, binary, name) for name in names}
                chosen |= set().union(*(rows for rows in named.values() if rows != inside))
                if outside or inside in named.values():
                    wide.append(inside)
    chosen |= sample([*groups, *wide], table, chosen=chosen)
    documents = [re.escape(path) for path in change.files if path.startswith("docs/") and path != TESTS]
    if documents:
        chosen |= set().union(*mentions(change.root, re.compile("|".join(documents)), listed).values())
    return chosen & listed


# ---- Windows の実機 ----

# 変えたら、選んだゲストを実機と実ホストの両方で確かめるもの (実機を動かす台本)。
NATIVE = r"^scripts/ci/(?:windows|windows-guests|native-guest)\.sh$"
# 製品の Windows でだけ作られる部分と、それを動かす台本 (sake-lint の changed-only が、他の crate の cfg(windows) を拒む。コマンドの
# 振る舞いは Linux の試験が確かめる)。
HOST = r"^(?:crates/sake-(?:host-native|rawread-ci)/|scripts/ci/(?:sake-windows\.sh|windows-guests\.sh|rawread))"
# 実機の環境を作る台本。
MACHINE = r"^scripts/ci/(?:audio-device|system-fonts|redist|timer_resolution|windows_profile|fonts)"


# 実機で一つに 7〜18 秒かかるゲスト (他は一秒もかからない)。変えたときと毎朝だけ動かし、標本には選ばない。
SLOW = frozenset({"dlgspy", "filetimes", "loaddx", "loadpairs", "strfold5"})


def spread(names, limit=NATIVE_SAMPLE):
    """並びから等間隔に `limit` 件まで。"""
    count = min(limit, len(names))
    return {names[at * len(names) // count] for at in range(count)}


def native_guests(change):
    """(実機で確かめるゲスト, sake の実ホストで動かすゲスト) の名前。None は全て。"""
    if matches(change, TOOLCHAIN) or matches(change, CHECKOUT):
        return None, None
    own, through = changed_guests(change)
    golden = [row["name"] for row in tomllib.loads(change.new(GUESTS))["guest"] if row.get("golden")]
    shared = golden if any(GUEST_TOOLS.match(path) for path in change.files) or matches(change, MACHINE) or matches(change, NATIVE) else [name for name in golden if name in through]
    native = {name for name in golden if name in own} | spread([name for name in shared if name not in SLOW])
    # 実ホストのゲストの結果は試験のジョブの偽ホストとも比べるので、実ホストを変えたときは標本でよい。
    return native, native | spread(golden) if matches(change, HOST) else set()


# ---- 他の検査 ----

def matches(change, pattern):
    return any(re.match(pattern, path) for path in change.files if path not in change.settled)




def flux_files(change):
    """Flux で中身を検査する変えたソース。None は全て。残りのソースの扱いは flux_flags。"""
    if matches(change, TOOLCHAIN) or matches(change, r"^scripts/ci/flux(?:-tool)?\.sh$"):
        return None
    return sorted(path for path in change.files if re.match(r"crates/(?!sake-lint/)[^/]+/(?:(?:src|build)/.*|build)\.rs$", path) and not path.endswith("proofs.rs") and (change.root / path).is_file())

# target の下の表を作るソース。
GENERATOR = re.compile(r"^(crates/[^/]+/build)(?:\.rs$|/(\w+)(?:\.rs$|/))")
# build.rs の中の、作る表の名前。
TABLE_NAME = re.compile(r'"(\w+\.rs)"')


def generated(change):
    """変えたソースが作る表の名前。

    build.rs の行ごとに、その行の作る表を引く: 行に名前があればその表、中の関数を呼ぶ行はその関数の作る表、どちらでもなければ同じ関数の
    変更した局所変数を読む行の表、結びつきが不明なら後続の全ての表、それも無ければその関数を呼ぶ行の作る表。build/ の下のモジュールの作る表は、それと、それを使う
    build/ の下のモジュールを、build.rs で呼ぶ行から引く。
    """
    found = set()
    for script in sorted({f"{match[1]}.rs" for path in change.files if (match := GENERATOR.match(path))}):
        lines = change.new(script).splitlines()
        inside = functions(change.new(script))
        named = [set() if "#[path" in line else set(TABLE_NAME.findall(line)) - {"build.rs"} for line in lines]
        called = [set(re.findall(r"\b(\w+)\(", line)) for line in lines]
        waiting = {line for _, _, start, count in change.hunks.get(script, []) for line in range(max(start, 1), start + max(count, 1)) if line <= len(lines)}

        beside = {}
        for path in sorted((change.root / script[:-3]).glob("**/*.rs")):
            module = path.relative_to(change.root / script[:-3]).parts[0].removesuffix(".rs")
            beside.setdefault(module, []).append(path)
        modules = {match[2] for path in change.files if (match := GENERATOR.match(path)) and f"{match[1]}.rs" == script and match[2]}
        while more := {name for name, paths in beside.items() if name not in modules and any(mentioned(path.read_text(encoding="utf-8"), modules) for path in paths)}:
            modules |= more
        waiting |= {at for at, line in enumerate(lines, 1) if mentioned(line, modules)}

        seen = set()
        while waiting:
            at = waiting.pop()
            if at in seen or not (around := [row for row in inside if row[1] <= at <= row[2]]):
                continue
            seen.add(at)
            within = {row for row in inside if row[0] in called[at - 1] and row not in around}
            here = named[at - 1].union(*(named[line - 1] for _, start, end in within for line in range(start, end + 1)))
            name, _, end = around[-1]
            if not here:
                binding = re.match(r"\s*let\s+(?:mut\s+)?(\w+)\s*=", lines[at - 1])
                if binding:
                    uses = {line for line in range(at + 1, end + 1)
                            if re.search(rf"\b{binding[1]}\b", lines[line - 1])}
                    if uses:
                        waiting |= uses
                        continue
                # 同じ値を複数の表に使う場合もある。結びつきが不明なら全てを選ぶ。
                here = set().union(*(named[line - 1] for line in range(at, end + 1)))
            found |= here
            if not here:
                waiting |= {line for line, calls in enumerate(called, 1) if name in calls}
    return found


def mentioned(text, modules):
    """`text` が `modules` のどれかの項目を使うか。"""
    return any(re.search(rf"\b{name}::", text) for name in modules)


def flux_packages(change, files):
    """`files` のある crate のうち、Flux で検査するもの。

    他の crate の中身は PR では検査しない。選ばなくても、変えた crate の依存は cargo が篩型を読む。選ぶと、変えていない sake の篩型を読む
    だけで 50 秒かかる (sake に依存しない翻訳器の PR も毎回待っていた)。変えた篩型を使う側は、main の run の flux-main が検査する。
    """
    folders = sorted({path.split("/")[1] for path in files})
    manifests = {name: tomllib.loads(change.new(f"crates/{name}/Cargo.toml") or "[package]") for name in folders}
    return [name for name, manifest in manifests.items() if manifest["package"].get("metadata", {}).get("flux", {}).get("enabled")]


def flux_flags(change, files):
    """`files` の中身だけを Flux で検査する旗。

    -Finclude から外れた項目は、その crate の中では篩型を信じるが、他の crate から使うと「検査に含めなかった項目」の誤りになる。
    変えていないソースは全て -Finclude-trusted に置き、中身を検査せずに篩型だけを使えるようにする。両方に当たる項目は検査され
    ないので、二つの集まりは重ねない。

    target は build.rs の作った表。-Finclude-trusted に置いた static を Flux は検査するので (sake の表だけで 75〜130 秒)、作る
    ソースを変えた表だけを -Finclude に置き、他はどちらにも置かない (全ての表は毎朝の run が検査する)。表の項目を他の crate の
    変えたソースが使えば、Flux は誤りにする (黙って通さない)。

    -Finclude が一つも無いと Flux は全てを検査するので、検査するソースが無ければ、どのソースにも当たらない集まりを置く。
    """
    chosen = {change.root / path for path in files}
    above = {folder for path in chosen for folder in path.parents}

    def rest(folder):
        for entry in sorted(folder.iterdir()):
            name = entry.relative_to(change.root).as_posix()
            if entry in above:
                yield from rest(entry)
            elif entry.is_dir():
                yield f"{name}/**"
            elif entry.suffix == ".rs" and entry not in chosen:
                yield name
    trusted = [*rest(change.root / "crates")]
    tables = [f"target/**/{name}" for name in sorted(generated(change))]
    return [f"-Finclude=glob:{path}" for path in [*files, *tables] or ["target/none"]] + [f"-Finclude-trusted=glob:{path}" for path in trusted]


# 旗を渡す環境変数 FLUXFLAGS に置けるバイト数。Linux は一つの環境変数を 128 KiB (MAX_ARG_STRLEN) までしか渡せない。残りは flux.sh の旗の分。
FLAG_BYTES = 120 * 1024


def flux_choice(change):
    """flux.sh の読む答え。一行目が検査する crate、二行目が旗。旗が環境変数に収まらないほど多くを変えたら、全てを検査する。"""
    files = flux_files(change)
    if files is None:
        return "ALL"
    flags = " ".join(flux_flags(change, files))
    return "ALL" if len(flags.encode()) > FLAG_BYTES else "\n".join([" ".join(flux_packages(change, files)), flags])


def select_proofs(change, table, proofs):
    """解く証明の名前。None は全て。`proofs` は今のソースの全ての証明 (`crate 証明の完全な名前`)。"""
    if table is None or matches(change, TOOLCHAIN):
        return None
    proofs = set(proofs)
    beside, rest = unmeasured(change, table, proofs, tests=False)
    # 台帳の行は証明の関数の名前だけで始まる。
    added = {row.partition("\t")[0] for row in change.added(PROOFS)}
    new = {name for name in proofs if name.rpartition("::")[2] in added}
    groups = [group & proofs for group in reaching(table, change)]
    if matches(change, BUILD) or matches(change, r"^scripts/ci/kani\.py$"):
        groups.append(proofs & set(table))
    return sample([*groups, rest], table) | beside | new


def job_bodies(text):
    """ci.yml のジョブの名前 -> 本文。"""
    parts = re.split(r"^  ([\w-]+):\n", text.partition("\njobs:\n")[2], flags=re.M)
    return dict(zip(parts[1::2], parts[2::2]))


def edited_jobs(change):
    """本文か、本文が直に呼ぶ台本を変えたジョブ。中身の選び方によらず一度走らせ、変えた段が動くことをその PR で確かめる。"""
    old, new = job_bodies(change.old(CI)), job_bodies(change.new(CI))
    return {name for name, body in new.items() if body != old.get(name) or any(path in change.files for path in re.findall(r"scripts/ci/[\w.-]+", body))}


def rewritten(change, job):
    """ジョブの本文だけを見て、変えたか (直に呼ぶ台本の変更は含まない)。"""
    return job_bodies(change.old(CI)).get(job) != job_bodies(change.new(CI)).get(job)


# Chrome で動かす製品 (sake-node の wasm32) に入るソース。入らない crate の名前を除くので、新しい crate は確かめる側に入る。
WASM = (r"^(?:crates/(?!sake-(?:bench|census|cli|harness|host-fake|host-native|lint|prof|rawread-ci|runner|testkit|wasmi|win16)/)[^/]+/(?:src/|build/|build\.rs$|Cargo\.toml$)"
        r"|Cargo\.(?:toml|lock)$|\.cargo/config\.toml$|rust-toolchain\.toml$|clippy\.toml$)")


# 配る wasm の作り方。crate のソースを変えただけの PR は wasm32 の検査だけをし、最適化した wasm は main の run が作る。
SHIPPED = r"^(?:Cargo\.toml$|\.cargo/config\.toml$|rust-toolchain\.toml$)"


# oracle の二つの組: この CPU・TestFloat・80386 の記録との比較 (checks/ の三つが使う crate) と、Win32 の型の表。片方だけを変えた PR が、もう片方の
# ヘッダの取り寄せ (20 秒) や命令の試験 (50 秒) を待っていた。
ORACLES = {
    "oracle-cpu": r"^(?:crates/sake-(?:cpu|x64|isa|harness)/|checks/(?:x86-oracle|testfloat|sst)/|scripts/ci/oracle\.sh$|docs/oracle-tests\.toml$|rust-toolchain\.toml$)",
    "oracle-types": r"^(?:crates/sake-win64/src/types/|checks/win32-types/|rust-toolchain\.toml$)",
}


# Windows の記録 (kikizake) との照合の、固定した版と照らし方。
KIKIZAKE = r"^(?:docs/kikizake\.rev$|scripts/ci/(?:test_)?(?:kikizake|api_evidence)\.py$)"


def trials(change):
    """継続ベンチで動かす体験版: 基準・入力の台本・一覧と入れ方の行を変えたものの sha。照らす仕掛けを変えたときは SAMPLE も
    (一番軽い数本で、仕掛けが動くことを確かめる)。全ての体験版は毎朝の run が動かす。"""
    found = {match[1] for path in change.files if (match := re.fullmatch(r"docs/trial-(?:bench|input)/([0-9a-f]+)\.(?:tsv|txt)", path)) and change.new(path)}
    for path in ("docs/trials.tsv", "docs/trial-installs.tsv"):
        if path in change.files:
            found |= {row.split("\t")[0] for row in change.added(path) if row and not row.startswith("#")} or {"SAMPLE"}
    if rewritten(change, "trials") or matches(change, r"^scripts/ci/(?:trials\.sh|(?:test_)?(?:trial|sokoban)\w*\.py)$"):
        found.add("SAMPLE")
    return found


def stages(change):
    """題名の画面に着くかを確かめる体験版: 台本・記録・台帳・一覧・入れ方の行を変えたものの sha。着いたかを決める仕掛けを変えたときは SAMPLE も。"""
    found = {match[1] for path in change.files if (match := re.match(r"docs/trial-scenes/([0-9a-f]+)/", path)) and change.new(path)}
    for path in ("docs/trials.tsv", "docs/trial-installs.tsv", "docs/trial-stages.tsv"):
        if path in change.files:
            found |= {row.split("\t")[0] for row in change.added(path) if row and not row.startswith("#")} or {"SAMPLE"}
    if rewritten(change, "trials") or matches(change, r"^scripts/ci/(?:trials\.sh|(?:test_)?trial_(?:scenes|stages)\.py)$|^node/(?:sake|stage)\.mjs$"):
        found.add("SAMPLE")
    return found


def jobs(change, tests, proofs):
    """ジョブの名前 -> この変更で要るか。`change` が None なら全て。

    性能のゲート (bench) と体験版 (trials) は、その基準・台本・測る仕掛けを変えたときだけ走らせ、製品の変更の影響は毎朝の run が確かめる
    (こた 2026-12-22「もっと！ドラスティックに」。二つが PR の run の長さと枠の大半を占めていた)。
    """
    if change is None:
        return dict.fromkeys(("test", "windows", "sake-windows", "trials", "kikizake", "cross", "stages", "oracle", *ORACLES, "bench", "kani", "flux", "wasm", "shipped", "arm64"), True)
    flux = flux_files(change)
    native, hosted = native_guests(change)
    wanted = {
        "test": tests is None or bool(tests),
        "windows": native != set(),
        "sake-windows": hosted != set(),
        "trials": trials(change) != set(),
        "kikizake": matches(change, KIKIZAKE) or rewritten(change, "trials"),
        "cross": matches(change, r"^(?:docs/(?:trials\.tsv$|trial-input/)|scripts/ci/trials\.sh$)"),
        "stages": stages(change) != set(),
        "oracle": any(matches(change, wanted) for wanted in ORACLES.values()),
        "bench": matches(change, r"^(?:Cargo\.toml$|\.cargo/config\.toml$|rust-toolchain\.toml$|node/bench|crates/sake-(?:bench|census|wasmi)/|docs/(?:bench|memory-budget)\.json|scripts/ci/bench)"),
        "kani": proofs is None or bool(proofs) or matches(change, r"^guest/crt/"),
        "flux": flux is None or bool(flux),
        "wasm": matches(change, WASM),
        "shipped": matches(change, SHIPPED) or "wasm" in edited_jobs(change),
        "arm64": matches(change, r"^(?:docs/tests-arm64\.txt$|crates/sake-(?:linux|arm64|process|files)/|crates/sake-testkit/(?:build|src/linux)\.rs$|crates/sake-guestbuild/|guest/linux/)"),
    }
    edited = edited_jobs(change)
    wanted |= {name: "oracle" in edited or matches(change, paths) for name, paths in ORACLES.items()}
    return {name: on or name in edited for name, on in wanted.items()}


def documented(change):
    """変えたソースの文書に試験 (doctest) のある crate。"""
    sources = [(path, match[1]) for path in change.files if (match := re.match(r"crates/([^/]+)/src/.*\.rs$", path)) and match[1] != "sake-lint"]
    return sorted({name for path, name in sources if "```" in change.new(path)})


# libm の既定の feature を足し合わせる、小さい crate。ワークスペースの全てを作ったときと feature がそろわないと、wasmi を別に作り直す。
UNIFIER = "sake-mpeg1"


# 単体試験 (`crate の名前` だけの binary) を、ライブラリと一度に作る crate と、それを走らせる crate・binary・feature。sake の試験の実行ファイルは
# crate の全てをもう一度コンパイルする。
LINKED = ("sake", "sake-unit::unit", "sake-unit/linked")


# 一つの引数の長さの目安 (バイト)。Linux は 128 KiB 以上の引数を受けない (MAX_ARG_STRLEN)。
ARGUMENT = 100_000


def joined(terms, limit=ARGUMENT):
    """`terms` を順に " or " でつないだ列。どれも `limit` バイトまでに分ける (一つで超える語はそれだけの列)。nextest は、並べた --filterset の
    どれかに合う試験を走らせる。"""
    parts, size = [], 0
    for term in terms:
        length = len(term.encode())
        if parts and size + len(" or ") + length <= limit:
            parts[-1].append(term)
            size += len(" or ") + length
        else:
            parts.append([term])
            size = length
    return [" or ".join(part) for part in parts]


# 一つの runner で走らせる試験の数。sake を最適化しない PR の試験は、四つの CPU で一本に 0.5 秒かかる (PR 212 で 2,836 本が 30 分の上限を超えた)。
TESTS_PER_JOB = 700


def listed_tests(change):
    """試験の一覧 (docs/tests.txt) の行。"""
    return {line for line in change.new(TESTS).splitlines() if line}


def write_tests(change, tests, folder, share="0/1"):
    """scripts/ci/test.sh へ、走らせる試験の行 (tests.txt) と、cargo の引数 (一行に一つ) を渡す。

    cargo の引数は二組に分ける: 単体試験 (lib.packages・lib.filters) と、名前のある binary (test.packages・test.filters)。`--lib` は選んだ全ての
    crate に効くので、一度に渡すと、sake の結合試験のために選んだ sake の単体試験まで作る。どちらの組も、同じ sake を使うように LINKED の
    feature をそろえる。documented は doctest の crate。いくつかの組に分けるときは、試験は組 `share` のものだけにし、doctest は初めの組が走らせる。
    """
    import kani
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    everything = tests is None
    parted = not share.endswith("/1")
    tests = set(kani.shared(listed_tests(change) if everything else tests, share))
    whole, runner, feature = LINKED
    shared = {f"--package={UNIFIER}", f"--package={runner.partition('::')[0]}", f"--features={feature}"}
    packages, filters = {"lib": set(), "test": set()}, {"lib": [], "test": []}
    for listed in sorted({row.partition(" ")[0] for row in tests}):
        binary = runner if listed == whole else listed
        krate, _, name = binary.partition("::")
        # (nextest は、コマンドの中の試験を `crate::bin/名前` と書く)
        target = f"--bin={name.removeprefix('bin/')}" if name.startswith("bin/") else f"--test={name}" if name else "--lib"
        group = "test" if name else "lib"
        packages[group] |= {*shared, f"--package={krate}", target}
        names = sorted(row.partition(" ")[2] for row in tests if row.partition(" ")[0] == listed)
        filters[group] += [f"--filterset=binary_id(={binary}) and ({part})" for part in joined([f"test(={name})" for name in names])]
    docs = [f"--package={name}" for name in documented(change)]
    if everything:
        docs = ["--exclude=sake-lint", "--workspace"]
        if not parted:
            packages, filters = {"lib": set(), "test": set(docs)}, {"lib": [], "test": []}
    elif f"--package={whole}" in docs:
        docs.append(f"--features={whole}/unit")
    files = {"tests.txt": sorted(tests), "documented": docs if share.startswith("0/") else []}
    for group in packages:
        files |= {f"{group}.packages": sorted(packages[group]), f"{group}.filters": filters[group]}
    for name, lines in files.items():
        (folder / name).write_text("".join(f"{line}\n" for line in lines), encoding="utf-8")


# リンターの、規則の中身でない行 (規則の一覧への登録・取り込み)。
LISTING = re.compile(r"^\s*(?:[\w:]+,(?:\s*[\w:]+,)*|(?:pub(?:\([^)]*\))? )?use .*;)$")


def rule_at(lines, at):
    """`at` 行目 (0 から) を中に持つ規則 (`Rule { id: "名前", .. }`) の名前。規則の外なら None。"""
    for line in reversed(lines[:at + 1]):
        if found := re.search(r'\bid: "([^"]+)"', line):
            return found[1]
        if re.match(r"(?: {4})?[}\]][,;]?$", line):
            return None
    return None


def lint_changed(change):
    """リンターの自己試験が確かめ直す、変えたファイルと、変えた規則 (`rule:名前`)。リンターのソースは、規則の中身か共通の道具を変えたものだけ。"""
    listed = []
    for path in change.files:
        if not (path.startswith("crates/sake-lint/src/") and path.endswith(".rs")):
            listed.append(path)
            continue
        texts = (change.old(path).splitlines(), change.new(path).splitlines())
        rows = [(lines, row) for a, b, c, d in change.hunks.get(path, []) for lines, at, count in ((texts[0], a, b), (texts[1], c, d)) for row in range(at - 1, at - 1 + count)]
        rules = {rule_at(lines, row) for lines, row in rows if not IDLE.match(lines[row]) and not LISTING.match(lines[row])}
        listed += [path if rule is None else f"rule:{rule}" for rule in sorted(rules, key=str)]
    return listed


def main(argv):
    match argv:
        case ["tests", base, folder, share]:
            change = Change(base)
            tests = select_tests(change, read_map(ROOT / TEST_MAP))
            write_tests(change, tests, folder, share)
        case ["lint", base, out]:
            Path(out).parent.mkdir(parents=True, exist_ok=True)
            Path(out).write_text("".join(f"{path}\n" for path in lint_changed(Change(base))), encoding="utf-8")
        case ["windows", base, out]:
            named = ["ALL" if guests is None else " ".join(sorted(guests)) for guests in native_guests(Change(base))]
            Path(out).write_text(f"native {named[0]}\nsake {named[1]}\n", encoding="utf-8", newline="\n")
        case ["flux", base]:
            print(flux_choice(Change(base)))
        case ["jobs", base]:
            import kani
            change = Change(base) if base else None
            every = kani.harnesses(ROOT)
            tests = select_tests(change, read_map(ROOT / TEST_MAP)) if change else None
            proofs = select_proofs(change, read_map(ROOT / KANI_MAP), every) if change else None
            for name, wanted in jobs(change, tests, proofs).items():
                print(f"{name}={'true' if wanted else 'false'}")
            # 継続ベンチで動かす体験版 (scripts/ci/trial_bench.py chosen の <選ぶ体験版>)。
            print(f"chosen-trials={'ALL' if change is None else ' '.join(sorted(trials(change)))}")
            print(f"chosen-stages={'ALL' if change is None else ' '.join(sorted(stages(change)))}")
            print(f"kani-shares={json.dumps(kani.shares(len(every if proofs is None else proofs)))}")
            # 毎朝の run は一つの組で走らせ、docs/tests.txt に無い試験も見つける (組に分けると、一覧の試験だけを選んで走らせる)。
            count = 0 if change is None else len(listed_tests(change) if tests is None else tests)
            print(f"test-shares={json.dumps(kani.shares(count, TESTS_PER_JOB))}")
            shown = {"試験": tests, "証明": proofs}
            print("、".join(f"{what} {'全て' if some is None else f'{len(some)} 件'}" for what, some in shown.items()), file=sys.stderr)
        case _:
            sys.exit("使い方: affected.py jobs BASE (BASE が空なら全て) | tests BASE DIR SHARE | lint BASE FILE | windows BASE FILE | flux BASE")


if __name__ == "__main__":
    main(sys.argv[1:])
