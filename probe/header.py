# 実機のコンパイラの出力 (d3dgen) を C の配列にする。
import re, sys
names, codes, errors = [], {}, []
for line in open(sys.argv[1], encoding="utf-8", errors="replace", newline="").read().split("\r\n"):
    m = re.fullmatch(r"== (\w+) (\S+)", line)
    if m: names.append(m[1]); codes[m[1]] = ""
    elif re.fullmatch(r"[0-9a-f]+", line): codes[names[-1]] += line
    elif line: errors.append(names[-1] + " " + line)
print("\n".join(errors), file=sys.stderr)
names = [n for n in names if codes[n]]
o = []
for n in names:
    b = bytes.fromhex(codes[n]); o.append(f"static const unsigned char SHADER_{n.upper()}[] = {{")
    o += ["    " + " ".join(f"0x{x:02x}," for x in b[i:i+24]) for i in range(0, len(b), 24)] + ["};"]
o.append("static const struct {\n    const char *name;\n    const unsigned char *code;\n    DWORD size;\n} SHADERS[] = {")
o += [f'    {{"{n}", SHADER_{n.upper()}, sizeof SHADER_{n.upper()}}},' for n in names] + ["};"]
open(sys.argv[2], "w", newline="\n").write("\n".join(o) + "\n")
