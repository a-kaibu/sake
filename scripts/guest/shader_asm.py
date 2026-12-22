#!/usr/bin/env python3
"""シェーダーの命令の文 (D3DDisassemble の書き方) を、版 4.0 の DXBC の入れ物にして C の配列で書く。

使い方: python3 -I scripts/guest/shader_asm.py guest/d3d11draw.asm > guest/d3d11draw_shaders.h

文は `shader 名前 vs_4_0` か `shader 名前 ps_4_0` で始まり、次の `shader` まで続く。入出力は `in v1.xyzw TEXCOORD0`・`out o0.xyzw SV_Position`
と書き、意味の名前から入出力の並びの区画を作る。他の行は D3DDisassemble と同じ。
"""
import hashlib
import re
import struct
import sys

OPCODES = {name: number for number, name in enumerate(
    "add and break breakc call callc case continue continuec cut default deriv_rtx deriv_rty discard div dp2 dp3 dp4 else emit emit_then_cut endif "
    "endloop endswitch eq exp frc ftoi ftou ge iadd if ieq ige ilt imad imax imin imul ine ineg ishl ishr itof label ld ld_ms log loop lt mad min max "
    "customdata mov movc mul ne nop not or resinfo ret retc round_ne round_ni round_pi round_z rsq sample sample_c sample_c_lz sample_l sample_d "
    "sample_b sqrt switch sincos udiv ult uge umul umad umax umin ushr utof xor".split())}
FILES = {"r": 0, "v": 1, "o": 2, "x": 3, "l": 4, "s": 6, "t": 7, "cb": 8, "icb": 9, "null": 13}
SYSTEMS = {"SV_Position": 1, "SV_VertexID": 6}
SHAPES = {"texture2d": 3, "texture3d": 5, "texturecube": 6, "texture2darray": 8}


def literal(text):
    """即値の語。"""
    if re.fullmatch(r"-?\d+", text):
        return int(text) & 0xFFFFFFFF
    if text.startswith("0x"):
        return int(text, 16)
    return struct.unpack("<I", struct.pack("<f", float(text)))[0]


def split(text):
    """括弧の外の `,` で分ける。"""
    parts, depth, start = [], 0, 0
    for at, char in enumerate(text):
        depth += (char in "([") - (char in ")]")
        if char == "," and depth == 0:
            parts.append(text[start:at].strip())
            start = at + 1
    return parts + [text[start:].strip()] if text.strip() else parts


def index(text):
    """番号の表し方と語。`r0.x + 3` なら一時のレジスタを足す。"""
    moved = re.fullmatch(r"(r\d+\.[xyzw])\s*\+\s*(\d+)", text)
    return (3, [int(moved[2])] + operand(moved[1], False)) if moved else (0, [int(text)])


def operand(text, written):
    """引数の語。"""
    negative, text = text.startswith("-"), text.lstrip("-")
    absolute, text = text.startswith("|"), text.strip("|")
    extra = [1 | (negative | absolute << 1) << 6] if negative or absolute else []
    high = 0x80000000 if extra else 0
    if text.startswith("l("):
        words = [literal(part.strip()) for part in text[2:-1].split(",")]
        return [high | FILES["l"] << 12 | (1 if len(words) == 1 else 2)] + extra + words
    if text == "null":
        return [FILES["null"] << 12]
    name, first, rest, parts = re.fullmatch(r"(icb|cb|[rvoxst])(\d*)((?:\[[^]]*\])*)(?:\.([xyzw]+))?", text).groups()
    indexes = ([(0, [int(first)])] if first else []) + [index(part) for part in re.findall(r"\[([^]]*)\]", rest)]
    token = high | FILES[name] << 12 | len(indexes) << 20
    for at, (form, _) in enumerate(indexes):
        token |= form << (22 + 3 * at)
    if name != "s" and (name != "t" or parts):
        numbers = ["xyzw".index(part) for part in parts or "xyzw"]
        if written:
            token |= 2 | sum(1 << number for number in numbers) << 4
        elif len(numbers) == 1:
            token |= 2 | 2 << 2 | numbers[0] << 4
        else:
            numbers += [numbers[-1]] * (4 - len(numbers))
            token |= 2 | 1 << 2 | sum(number << (4 + 2 * at) for at, number in enumerate(numbers))
    return [token] + extra + [word for _, words in indexes for word in words]


def declaration(name, rest):
    """宣言の語。無ければ None。"""
    parts = split(rest)
    if name == "dcl_temps":
        return [104, int(rest)]
    if name == "dcl_constantbuffer":
        slot, size = re.fullmatch(r"cb(\d+)\[(\d+)\]", parts[0]).groups()
        return [89 | (parts[1] == "dynamicIndexed") << 11, 8 << 12 | 2 << 20 | 0xE46, int(slot), int(size)]
    if name == "dcl_sampler":
        return [90 | (parts[1:] == ["mode_comparison"]) << 11] + operand(parts[0], False)
    if name.startswith("dcl_resource_"):
        return [88 | SHAPES[name[len("dcl_resource_"):]] << 11] + operand(rest, False) + [0x5555]
    if name == "dcl_indexableTemp":
        array, size = re.fullmatch(r"x(\d+)\[(\d+)\], 4", rest).groups()
        return [105, int(array), int(size), 4]
    return None


def instruction(name, rest):
    """命令の語。"""
    flags = 0
    if name.endswith("_sat"):
        name, flags = name[:-4], 1 << 13
    if name.endswith("_nz"):
        name, flags = name[:-3], 1 << 18
    elif name in ("if_z", "discard_z", "breakc_z"):
        name = name[:-2]
    reads_only = name in ("if", "discard", "breakc", "retc")
    writes = 0 if reads_only else 2 if name in ("imul", "umul", "udiv", "sincos") else 1
    words = []
    for at, part in enumerate(split(rest)):
        words += operand(part, at < writes)
    return [OPCODES[name] | flags] + words


def signature(entries):
    """入出力の並びの区画。"""
    names, body = b"", b""
    start = 8 + 24 * len(entries)
    for semantic, register, mask, used in entries:
        name, number = re.fullmatch(r"(\w*?)(\d*)", semantic).groups()
        system = SYSTEMS.get(name, 0)
        body += struct.pack("<IIIIIBBH", start + len(names), int(number or 0), system, 1 if name == "SV_VertexID" else 3, register, mask, used, 0)
        names += name.encode() + b"\0"
    names += b"\xab" * (-len(names) % 4)
    return struct.pack("<II", len(entries), 8) + body + names


def checksum(data):
    """DXBC の計算値: 終わりの埋め方だけの違う MD5。"""
    bits = len(data) * 8
    whole, rest = data[:len(data) // 64 * 64], data[len(data) // 64 * 64:]
    if len(rest) >= 56:
        whole += (rest + b"\x80").ljust(64, b"\0")
        rest = b""
        tail = struct.pack("<I", bits & 0xFFFFFFFF).ljust(60, b"\0")
    else:
        tail = (struct.pack("<I", bits & 0xFFFFFFFF) + rest + b"\x80").ljust(60, b"\0")
    whole += tail + struct.pack("<I", (bits >> 2 | 1) & 0xFFFFFFFF)
    return digest(whole)


def digest(blocks):
    """埋め終えた塊の MD5 の状態。"""
    state = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476]
    turns = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]]
    sines = [int(abs(__import__("math").sin(at + 1)) * 2 ** 32) for at in range(64)]
    for start in range(0, len(blocks), 64):
        words = struct.unpack("<16I", blocks[start:start + 64])
        a, b, c, d = state
        for at in range(64):
            kind = at // 16
            mix = [(b & c) | (~b & d), (d & b) | (~d & c), b ^ c ^ d, c ^ (b | ~d)][kind] & 0xFFFFFFFF
            word = words[[at, 5 * at + 1, 3 * at + 5, 7 * at][kind] % 16]
            total = (a + mix + sines[at] + word) & 0xFFFFFFFF
            turn = turns[kind][at % 4]
            a, d, c, b = d, c, b, (b + (total << turn | total >> (32 - turn))) & 0xFFFFFFFF
        state = [(old + new) & 0xFFFFFFFF for old, new in zip(state, (a, b, c, d))]
    return struct.pack("<4I", *state)


def shader(model, lines):
    """一つのシェーダーの入れ物。"""
    kind = {"vs_4_0": 1, "ps_4_0": 0}[model]
    inputs, outputs, code = [], [], []
    for line in lines:
        name, _, rest = line.partition(" ")
        if name in ("in", "out"):
            register, semantic = rest.split()
            file, number, parts = re.fullmatch(r"([vo])(\d+)\.(\w+)", register).groups()
            mask = sum(1 << "xyzw".index(part) for part in parts)
            system = SYSTEMS.get(semantic, 0)
            if name == "in":
                inputs.append((semantic, int(number), mask, mask))
                opcode = (97 if semantic == "SV_VertexID" else 95) if kind == 1 else (100 if system else 98)
                opcode = 96 if semantic == "SV_VertexID" else opcode
                words = [opcode | (2 << 11 if kind == 0 else 0)] + operand(register, True) + ([system] if system else [])
            else:
                outputs.append((semantic, int(number), mask, 0xF ^ mask))
                words = [103 if system else 101] + operand(register, True) + ([system] if system else [])
        else:
            words = declaration(name, rest) or instruction(name, rest)
        code += [words[0] | len(words) << 24] + words[1:]
    chunk = struct.pack(f"<{len(code) + 2}I", kind << 16 | 0x40, len(code) + 2, *code)
    parts = [(b"ISGN", signature(inputs)), (b"OSGN", signature(outputs)), (b"SHDR", chunk)]
    offset, table, body = 32 + 4 * len(parts), b"", b""
    for tag, data in parts:
        table += struct.pack("<I", offset + len(body))
        body += tag + struct.pack("<I", len(data)) + data
    size = 32 + len(table) + len(body)
    covered = struct.pack("<III", 1, size, len(parts)) + table + body
    return b"DXBC" + checksum(covered) + covered


def main():
    path = sys.argv[1]
    with open(path, encoding="utf-8") as file:
        lines = [line.split("//")[0].strip() for line in file]
    found = []
    for line in filter(None, lines):
        if line.startswith("shader "):
            _, name, model = line.split()
            found.append((name, model, []))
        else:
            found[-1][2].append(line)
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    print(f"/* scripts/guest/shader_asm.py が {path.rsplit('/', 1)[-1]} から作った。手で直さない。 */")
    for name, model, body in found:
        words = struct.unpack(f"<{len(shader(model, body)) // 4}I", shader(model, body))
        print(f"static const DWORD {name.upper()}[] = {{")
        for at in range(0, len(words), 10):
            print("    " + " ".join(f"0x{word:08X}u," for word in words[at:at + 10]))
        print("};")


if __name__ == "__main__":
    main()
