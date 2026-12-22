#!/usr/bin/env python3
"""Arm の機械可読の仕様 (AARCHMRS の Instructions.json) から、A64 の命令の形の表を作る。

使い方: encodings.py Instructions.json > crates/sake-arm64/tests/arm64/encodings.tsv

一行は、名前・32 ビットの形 (0・1・x)・種類。種類は次の三つ。
- integer: この CPU (Armv8.0-A と CRC32 と LSE) にある、汎用レジスタの命令
- vector: この CPU にある、浮動小数点と SIMD の命令
- absent: 後の機能の命令 (この CPU では未定義か、知らせの番号なら何もしない)
SVE と SME (上の op0 が丸ごと空く) は、形が多く、全て absent なので載せない。
"""
import json
import sys

PRESENT = {"FEAT_AdvSIMD", "FEAT_FP", "FEAT_CRC32", "FEAT_LSE"}
VECTOR = {"FEAT_AdvSIMD", "FEAT_FP"}
LEFT_OUT = {"sve", "sme", "mortlach"}


def features(node):
    """条件が要る機能の名前。"""
    if node["_type"] == "AST.Function":
        return {node["arguments"][0]["value"]} if node["name"] == "IsFeatureImplemented" else set()
    found = set()
    for key in ("left", "right", "expr"):
        if isinstance(node.get(key), dict):
            found |= features(node[key])
    return found


def possible(node):
    """この CPU で条件が成り立ちうるか。欄の値による条件は、成り立つ値があるものとする。"""
    kind = node["_type"]
    if kind == "AST.Function" and node["name"] == "IsFeatureImplemented":
        return node["arguments"][0]["value"] in PRESENT
    if kind == "AST.Bool":
        return node["value"]
    if kind == "AST.BinaryOp" and node["op"] == "&&":
        return possible(node["left"]) and possible(node["right"])
    if kind == "AST.BinaryOp" and node["op"] == "||":
        return possible(node["left"]) or possible(node["right"])
    if features(node):
        raise SystemExit(f"読み方の決まっていない条件: {json.dumps(node)[:200]}")
    return True


def rows(node, bits, conditions):
    bits = list(bits)
    for value in (node.get("encoding") or {"values": []})["values"]:
        start, width = value["range"]["start"], value["range"]["width"]
        fixed = value["value"]["value"].strip("'")
        for at in range(width):
            if fixed[at] in "01":
                # 「こうあるべき」のビット (should_be_mask) も、公式の擬似コードは違えば未定義にする。
                bits[32 - start - width + at] = fixed[at]
    if node.get("condition"):
        conditions = [*conditions, node["condition"]]
    if node["_type"] == "Instruction.Instruction":
        needs = set().union(*map(features, conditions))
        kind = "absent" if not all(map(possible, conditions)) else "vector" if needs & VECTOR else "integer"
        yield node["name"], "".join(bits), kind
        return
    for child in node.get("children") or []:
        if child["name"] not in LEFT_OUT:
            yield from rows(child, bits, conditions)


def main():
    with open(sys.argv[1], encoding="utf-8") as file:
        spec = json.load(file)
    meta = spec["_meta"]
    a64 = next(item for item in spec["instructions"] if item["name"] == "A64")
    print(f"# checks/arm64-oracle/encodings.py が Arm の AARCHMRS ({meta['version']['ref']}、BSD 3-Clause) から作った。手で直さない。")
    print(f"# {meta['license']['copyright']}")
    with open(sys.argv[0].replace("encodings.py", "arm-notice.txt"), encoding="utf-8") as notice:
        for line in notice:
            print(f"# {line.rstrip()}".rstrip())
    print("# 名前<TAB>形 (上のビットから)<TAB>種類")
    for row in sorted(set(rows(a64, "x" * 32, []))):
        print("\t".join(row))


main()
