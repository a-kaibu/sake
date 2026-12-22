"""Isla が公式の Sail のモデルから導いた式を、Kani の証明が読む Rust の関数に変える。

    python3 -I isla.py words                     証明する命令の語を、一行に一つ書き出す
    python3 -I isla.py rust 記録のディレクトリ   それぞれの語の記録 (語.txt) を Rust の関数に変えて書き出す

Isla は、命令の語一つを記号の値のレジスタで実行し、経路ごとに、その経路に入る条件とレジスタへ書く値を SMT-LIB の
ビットベクトルの式で出す。式は全ての値について成り立つので、参照実行器の結果と等しいことを Kani で示せば、その語の実行が
全ての値で公式の仕様と一致する。

知らない式・レジスタ・事象に会えば、読み飛ばさずに落とす。
"""

import re
import sys
from pathlib import Path

ENCODINGS = Path(__file__).resolve().parents[2] / "crates/sake-arm64/tests/arm64/encodings.tsv"

# 命令の種類 -> 証明の組。証明は組ごとに一つ。組に入れない種類とその理由は LEFT。
FAMILIES = [
    ("sums", r"(ADD|SUB)_\d+_addsub_(ext|imm|shift)"),
    ("sums_with_flags", r"(ADDS|SUBS)_\d+S?_addsub_(ext|imm|shift)"),
    ("sums_with_carry", r"(ADC|SBC)S?_\d+_addsub_carry"),
    ("logic", r"(AND|BIC|EOR|EON|ORR|ORN)_\d+_log_(imm|shift)"),
    ("logic_with_flags", r"(ANDS|BICS)_\d+S?_log_(imm|shift)"),
    ("bitfields", r"((BFM|SBFM|UBFM)_\d+M_bitfield|EXTR_\d+_extract)"),
    ("wide_moves", r"MOV[KNZ]_\d+_movewide"),
    ("conditional_compares", r"CCM[NP]_\d+_condcmp_(imm|reg)"),
    ("conditional_selects", r"CS(EL|INC|INV|NEG)_\d+_condsel"),
    ("variable_shifts", r"(ASRV|LSLV|LSRV|RORV)_\d+_dp_2src"),
    ("reversals", r"(RBIT|REV|REV16|REV32)_\d+_dp_1src"),
    # 掛け算の回路は、一つの証明に並べるほど解くのが難しくなるので、二つずつに分ける。
    ("narrow_products", r"M(ADD|SUB)_32A_dp_3src"),
    ("wide_products", r"M(ADD|SUB)_64A_dp_3src"),
    ("widening_products", r"UM(ADD|SUB)L_64WA_dp_3src"),
]
LEFT = {
    r"[SU]DIV_\d+_dp_2src": "Isla は記号の値の実数の割り算を持たない",
    r"CRC32C?[BHWX]_\d+C_dp_2src": "Isla の経路が、読む値のビットの数だけ倍々に増える",
    r"CL[SZ]_\d+_dp_1src": "Isla の経路が読む値のビットの数だけあり、式が大きい",
    r"(SM(ADD|SUB)L_64WA|[SU]MULH_64)_dp_3src": "符号を広げた数の掛け算と 128 ビットの積は、同じ式どうしでも、証明器が上限の時間の中で一致を示せない",
    r"ADRP?_only_pcreladdr": "Isla は PC を決まった値で実行する",
}
# 登録番号でないビットに順に入れる並び。端 (全て 0、全て 1) と、その間。
PATTERNS = ["0" * 32, "1" * 32, "0011" * 8]


def fail(message):
    raise SystemExit(message)


def family(name):
    """命令の種類の組。組に入れない種類は None。"""
    for group, form in FAMILIES:
        if re.fullmatch(form, name):
            return group
    if any(re.fullmatch(form, name) for form in LEFT):
        return None
    fail(f"{name}: 証明の組も、入れない理由も無い")


def words():
    """(組, 命令の種類, 語) の一覧。レジスタは X0 <- X1, X2, X3 に決める。"""
    found = {}
    for line in ENCODINGS.read_text(encoding="utf-8").splitlines():
        if line.startswith("#") or not line:
            continue
        name, form, kind = line.split("\t")
        # 整数の計算の命令 (公式の表の Data Processing の Immediate と Register) だけ。
        if kind != "integer" or not (form[3:6] == "100" or form[4:7] == "101"):
            continue
        group = family(name)
        if group is None:
            continue
        registers = {}
        if "condcmp" not in name:
            registers |= {27 + bit: "0" for bit in range(5)}
        if "movewide" not in name:
            registers |= {22 + bit: f"{1:05b}"[bit] for bit in range(5)}
        if "_imm" not in name and "movewide" not in name and "bitfield" not in name and "1src" not in name:
            registers |= {11 + bit: f"{2:05b}"[bit] for bit in range(5)}
        if "3src" in name:
            registers |= {17 + bit: f"{3:05b}"[bit] for bit in range(5)}
        for pattern in PATTERNS:
            bits = "".join(bit if bit != "x" else registers.get(at, pattern[at]) for at, bit in enumerate(form))
            found.setdefault(int(bits, 2), (group, name, int(bits, 2)))
    return sorted(found.values(), key=lambda row: ([group for group, _ in FAMILIES].index(row[0]), row[1], row[2]))


def parse(text):
    """S 式の並び。"""
    tokens = re.findall(r'"[^"]*"|\|[^|]*\||[()]|[^\s()|"]+', re.sub(r" ; .*", "", text))
    stack = [[]]
    for token in tokens:
        if token == "(":
            stack.append([])
        elif token == ")":
            done = stack.pop()
            stack[-1].append(done)
        else:
            stack[-1].append(token)
    if len(stack) != 1:
        fail("括弧が合わない")
    return stack[0]


def native(width):
    """幅を収める最も小さい Rust の型の幅。"""
    return next(size for size in (8, 16, 32, 64, 128) if width <= size)


def literal(value, width):
    return f"{value:#x}_u{native(width)}"


def masked(expression, width):
    size = native(width)
    return expression if width == size else f"({expression} & {literal((1 << width) - 1, width)})"


def convert(expression, width, to):
    """上の桁の無い式の型を変える。"""
    return expression if native(width) == native(to) else f"({expression} as u{native(to)})"


def signed(expression, width):
    """符号つきの i128 としての値。"""
    return f"signed({convert(expression, width, 128)}, {width})"


class Rust:
    """SMT-LIB の式から Rust の式へ。式は (Rust の式, 幅)、真偽値は幅 0。"""

    def __init__(self, scope):
        self.scope = scope
        # 0 で広げた式の名前。
        self.widened = set()

    def pair(self, items):
        (a, width), (b, other) = map(self.expression, items)
        if width != other:
            fail(f"幅が違う: {items}")
        return a, b, width

    def natural(self, node):
        """符号つきで読んでも負にならないと分かる式か (0 で広げた式)。"""
        return (isinstance(node, str) and node in self.widened) or (isinstance(node, list) and isinstance(node[0], list) and node[0][:2] == ["_", "zero_extend"] and int(node[0][2]) > 0)

    def power(self, node):
        """正の 2 の冪の定数なら、その値。割り算の余りはビットの積になる (証明器に割り算の回路を作らせない)。"""
        if not isinstance(node, str) or not node.startswith("#x"):
            return None
        value = int(node[2:], 16)
        return value if value.bit_count() == 1 and value < 1 << (4 * (len(node) - 2) - 1) else None

    def expression(self, node):
        if isinstance(node, str):
            if node.startswith("#x"):
                width = 4 * (len(node) - 2)
                return literal(int(node[2:], 16), width), width
            if node.startswith("#b"):
                width = len(node) - 2
                return literal(int(node[2:], 2), width), width
            if node in ("true", "false"):
                return node, 0
            if node not in self.scope:
                fail(f"知らない名前 {node}")
            return node, self.scope[node]
        head, *items = node
        if isinstance(head, list) and head[:2] == ["_", "extract"]:
            high, low = int(head[2]), int(head[3])
            if low == 0 and isinstance(items[0], list) and items[0][0] in ("bvadd", "bvsub", "bvmul"):
                # 和・差・積の下位は、項の下位だけで決まる。先に切り詰めれば、証明器の掛け算の回路が小さくなる。
                return self.expression([items[0][0], *([head, item] for item in items[0][1:])])
            if isinstance(items[0], list) and isinstance(items[0][0], list) and items[0][0][1] in ("zero_extend", "sign_extend"):
                # 広げる前の桁だけを取るなら、広げない。
                inner, width = self.expression(items[0][1])
                if low == 0 and high + 1 == width:
                    return inner, width
            value, width = self.expression(items[0])
            shifted = value if low == 0 else f"({value} >> {low})"
            wanted = high - low + 1
            narrow = convert(shifted, width, wanted)
            return (narrow if low == 0 and wanted == width else masked(narrow, wanted)), wanted
        if isinstance(head, list) and head[:2] == ["_", "zero_extend"]:
            value, width = self.expression(items[0])
            return convert(value, width, width + int(head[2])), width + int(head[2])
        if isinstance(head, list) and head[:2] == ["_", "sign_extend"]:
            value, width = self.expression(items[0])
            wide = width + int(head[2])
            return masked(f"({signed(value, width)} as u{native(wide)})", wide), wide
        if head == "_" and items[0].startswith("bv"):
            width = int(items[1])
            return literal(int(items[0][2:]) % (1 << width), width), width
        if head == "ite":
            condition, none = self.expression(items[0])
            a, b, width = self.pair(items[1:])
            if none != 0:
                fail(f"条件が真偽値でない: {node}")
            return f"(if {condition} {{ {a} }} else {{ {b} }})", width
        if head == "=":
            a, b, _ = self.pair(items)
            return f"({a} == {b})", 0
        if head in ("and", "or", "not"):
            parts = [self.expression(item) for item in items]
            if any(width != 0 for _, width in parts):
                fail(f"真偽値でない: {node}")
            if head == "not":
                return f"(!{parts[0][0]})", 0
            return "(" + {"and": " && ", "or": " || "}[head].join(value for value, _ in parts) + ")", 0
        if head == "concat":
            # 同じ 1 ビットを並べたものは、符号を広げた形。
            repeated, rest = 1, node
            while isinstance(rest[2], list) and rest[2][0] == "concat" and rest[2][1] == node[1]:
                repeated, rest = repeated + 1, rest[2]
            value, width = self.expression(node[1])
            if width == 1 and repeated > 1:
                value, width = masked(f"({signed(value, 1)} as u{native(repeated)})", repeated), repeated
                node = rest
            low, other = self.expression(node[2])
            wide = width + other
            return f"(({convert(value, width, wide)} << {other}) | {convert(low, other, wide)})", wide
        if head == "bvnot":
            value, width = self.expression(items[0])
            return masked(f"(!{value})", width), width
        if head == "bvsrem" and self.natural(items[0]) and (power := self.power(items[1])) is not None:
            value, width = self.expression(items[0])
            return f"({value} & {literal(power - 1, width)})", width
        a, b, width = self.pair(items)
        if head in ("bvand", "bvor", "bvxor"):
            return f"({a} {({'bvand': '&', 'bvor': '|', 'bvxor': '^'})[head]} {b})", width
        if head in ("bvadd", "bvsub", "bvmul"):
            return masked(f"{a}.wrapping_{head[2:]}({b})", width), width
        if head in ("bvslt", "bvsle", "bvsgt", "bvsge"):
            sign = {"bvslt": "<", "bvsle": "<=", "bvsgt": ">", "bvsge": ">="}[head]
            return f"({signed(a, width)} {sign} {signed(b, width)})", 0
        if head in ("bvult", "bvule", "bvugt", "bvuge"):
            sign = {"bvult": "<", "bvule": "<=", "bvugt": ">", "bvuge": ">="}[head]
            return f"({a} {sign} {b})", 0
        if head in ("bvshl", "bvlshr"):
            shift = {"bvshl": "<<", "bvlshr": ">>"}[head]
            if fixed := re.fullmatch(r"(0x[0-9a-f]+)_u\d+", b):
                count = int(fixed[1], 16)
                if count >= width:
                    return literal(0, width), width
                return (a if count == 0 else masked(f"({a} {shift} {count})", width)), width
            return masked(f"(if {b} < {width} {{ {a} {shift} {b} }} else {{ 0 }})", width), width
        if head == "bvashr":
            return masked(f"(({signed(a, width)} >> (if {b} < {width} {{ {b} }} else {{ {width - 1} }})) as u{native(width)})", width), width
        if head == "bvsrem":
            return masked(f"(({signed(a, width)} % {signed(b, width)}) as u{native(width)})", width), width
        fail(f"知らない式 {head}")


def bare(expression):
    """全体を囲む括弧を外す。"""
    depth = 0
    for at, char in enumerate(expression):
        depth += (char == "(") - (char == ")")
        if depth == 0:
            return expression[1:-1] if char == ")" and at == len(expression) - 1 and expression[0] == "(" else expression
    fail(f"括弧が合わない {expression}")


def used(lines, writes):
    """後で使う名前の行だけを残す。"""
    kept, seen = [], set(re.findall(r"\w+", " ".join(writes)))
    for line in reversed(lines):
        if line.startswith("let ") and re.match(r"let (\w+)", line)[1] not in seen:
            continue
        seen |= set(re.findall(r"\w+", line))
        kept.append(line)
    return kept[::-1]


# 公式のモデルの内側の変数。命令の結果ではない。
INNER = {"SEE", "__isla_vector_gpr", "SPESampleInFlight"}


def path(trace):
    """一つの経路を、条件が合えば終わりの状態を返すブロックにする。"""
    lines, scope, writes = [], {}, []
    rust = Rust(scope)
    started = False
    for event in trace[1:]:
        kind = event[0]
        if not started:
            started = kind == "cycle"
            continue
        if kind in ("branch", "define-enum"):
            continue
        if kind == "declare-const":
            if event[2][:2] != ["_", "BitVec"]:
                fail(f"知らない型 {event}")
            scope[event[1]] = int(event[2][2])
            lines.append(f"let {event[1]}: u{native(scope[event[1]])} = kani::any();")
        elif kind == "define-const":
            value, scope[event[1]] = rust.expression(event[2])
            if rust.natural(event[2]):
                rust.widened.add(event[1])
            lines.append(f"let {event[1]} = {bare(value)};")
        elif kind == "assert":
            value, width = rust.expression(event[1])
            if width != 0:
                fail(f"条件が真偽値でない: {event}")
            lines.append(f"if !{value} {{ break 'path; }}")
        elif kind in ("read-reg", "write-reg"):
            name, field, value = event[1].strip("|"), event[2], event[3]
            if name in INNER or (name == "_PC" and kind == "read-reg"):
                continue
            if (number := re.fullmatch(r"R(\d+)", name)) and field == "nil":
                if kind == "read-reg":
                    if lines[-1] != f"let {value}: u64 = kani::any();":
                        fail(f"読んだ値が新しい名前でない: {event}")
                    lines[-1] = f"let {value} = x(cpu, {number[1]});"
                else:
                    written, width = rust.expression(value)
                    if width != 64:
                        fail(f"レジスタの幅が違う: {event}")
                    writes.append(f"set(&mut end, {number[1]}, {bare(written)});")
            elif name == "PSTATE" and (flag := re.fullmatch(r"\|([NZCV])\|", field[0][2] if len(field) == 1 else "")):
                flag, value = flag[1].lower(), value[2][1]
                if kind == "read-reg":
                    scope[value] = 1
                    lines.append(f"let {value} = u8::from(cpu.nzcv.{flag});")
                else:
                    written, width = rust.expression(value)
                    if width != 1:
                        fail(f"フラグの幅が違う: {event}")
                    writes.append(f"end.nzcv.{flag} = {written} == 1;")
            else:
                fail(f"知らないレジスタ {event}")
        else:
            fail(f"知らない事象 {kind}")
    if not started:
        fail("命令の始まりが無い")
    return ["'path: {", *("    " + line for line in used(lines, writes)), "    let mut end = *cpu;", *("    " + write for write in writes), "    return Some(end);", "}"]


def rust(records):
    print("//! Isla が公式の Arm の Sail のモデルから導いた、命令の語ごとの終わりの状態。")
    print("//!")
    print("//! `checks/arm64-oracle/isla.sh` が書き出す。手で直さない。")
    print()
    print("use super::{agree, data, set, signed, x};")
    print("use crate::state::Cpu;")
    groups, unassigned = {}, []
    for group, name, word in words():
        traces = parse((records / f"{word:08x}.txt").read_text(encoding="utf-8"))
        if any(trace[0] != "trace" for trace in traces) or not traces:
            fail(f"{word:08x} {name}: Isla が誤りを出した")
        # どの経路も結果を書かない語は、割り当ての無い (Undefined の) 語。
        if not any(event[0] == "write-reg" and event[1].strip("|") not in INNER for trace in traces for event in trace[1:]):
            unassigned.append(word)
            continue
        groups.setdefault(group, []).append(word)
        print()
        print(f"/// {name}")
        print(f"fn w{word:08x}(cpu: &Cpu) -> Option<Cpu> {{")
        for trace in traces:
            for line in path(trace):
                print("    " + line)
        print("    None")
        print("}")
    for group, members in groups.items():
        print()
        print(f"pub(super) fn {group}(start: &Cpu) {{")
        for word in members:
            print(f"    agree(start, const {{ data({word:#010x}) }}, w{word:08x});")
        print("}")
    print()
    print("/// 命令の種類の形に合うが、公式のモデルが何もせずに拒む語。")
    print(f"pub(super) const UNASSIGNED: [u32; {len(unassigned)}] = [")
    for word in unassigned:
        print(f"    {word:#010x},")
    print("];")


def main(arguments):
    match arguments:
        case ["words"]:
            for _, _, word in words():
                print(f"{word:08x}")
        case ["rust", records]:
            rust(Path(records))
        case _:
            fail(__doc__)


main(sys.argv[1:])
