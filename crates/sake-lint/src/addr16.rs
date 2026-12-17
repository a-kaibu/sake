//! 16 ビットの番地 (接頭辞 0x67): 解読し、全ての実行の形で同じく 2^16 で回す。
//!
//! - Borland の C++ の実行時の部品 (吉里吉里2 など) は TLS の表を `mov edx, fs:[2Ch]` を 0x67 つきで読む。
//!   0x67 を対応範囲の外にすると、その実行ファイルは最初の数百命令で止まる。
//! - 実効アドレスを求める所 (参照実行器・Guest SSA・Wasm の翻訳) はどれも番地の幅で回す。一つでも回さないと、
//!   翻訳した実行だけが 0x10000 より上を読み書きする (差分試験が 0x67 を選ぶ)。
//! - BT 系のレジスタのビット番号は、進んだ先の実効アドレスも回す。文字列命令・LOOP・JCXZ は SI・DI・CX を
//!   数え、上位の 16 ビットを残す。
//! - 振る舞いは Windows 実機の golden (guest/addr16.golden) で確かめる。

use crate::{Repo, Report, Rule};

const DECODE: &str = "crates/sake-cpu/src/decode.rs";
const EXEC: &str = "crates/sake-cpu/src/exec.rs";
const STRING: &str = "crates/sake-cpu/src/exec/ops.rs";
const EXECUTE: &str = "crates/sake-cpu/src/exec/execute.rs";
const LIFT: &str = "crates/sake-ssa/src/lift.rs";
const EMIT: &str = "crates/sake-wasm/src/emit.rs";
const EMIT_BIT: &str = "crates/sake-wasm/src/emit/ops/arith.rs";
const EMIT_STRING: &str = "crates/sake-wasm/src/emit/ops/string.rs";
const DIFFERENTIAL: &str = "crates/sake-wasm/tests/differential/harness.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 9] = [
    (DECODE, "            0x67 => prefixes.addr = AddrSize::A16,", "0x67 の命令を対応範囲の外にして、Borland の実行時の部品が止まる"),
    (EXEC, "    base.wrapping_add(index).wrapping_add(mem.disp) & mem.addr.mask()", "参照実行器が 16 ビットの実効アドレスを 2^16 で回さない"),
    (STRING, "        let (si, di, cx) = (addr.reg(Reg::Esi), addr.reg(Reg::Edi), addr.reg(Reg::Ecx));", "16 ビットの番地の文字列命令が ESI・EDI・ECX の全体を使う"),
    (EXECUTE, "                let counter = addr.reg(Reg::Ecx);", "16 ビットの番地の LOOP・JCXZ が ECX の全体を数える"),
    (LIFT, "        self.wrap(sum, mem.addr)\n    }", "Guest SSA が 16 ビットの実効アドレスを回さず、最適化の段だけが違う番地を読む"),
    (EMIT, "        self.wrap(mem.addr);\n    }", "baseline の翻訳が 16 ビットの実効アドレスを回さない"),
    (EMIT_BIT, "            if mem.addr == AddrSize::A16 {", "翻訳した BT 系が、ビット番号で進んだ先の 16 ビットの実効アドレスを回さない"),
    (EMIT_STRING, "    let (si, di, cx) = (addr.reg(Reg::Esi), addr.reg(Reg::Edi), addr.reg(Reg::Ecx));", "翻訳した 16 ビットの番地の文字列命令が ESI・EDI・ECX の全体を使う"),
    (DIFFERENTIAL, "instruction_bytes(rng, &[0x66, 0x67, ", "翻訳と参照実行器の差分試験が 0x67 の命令を選ばない"),
];

/// 0x67 を解読し、全ての実行の形で番地の幅で回す。
pub fn addr16(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
}

/// 自己試験: 0x67 を対応範囲の外に戻す。
fn refused(repo: &mut Repo) {
    repo.edit(DECODE, |text| text.replace(&["0x67 => prefixes.addr = ", "AddrSize::A16,"].concat(), "0x67 => return Err(DecodeError::Unsupported),"));
}

/// 自己試験: 参照実行器が回さない。
fn unwrapped_exec(repo: &mut Repo) {
    repo.edit(EXEC, |text| text.replace(&["wrapping_add(mem.disp) & ", "mem.addr.mask()"].concat(), "wrapping_add(mem.disp)"));
}

/// 自己試験: 文字列命令が 32 ビットのレジスタを使う。
fn wide_string(repo: &mut Repo) {
    repo.edit(STRING, |text| text.replace(&["let (si, di, cx) = (addr.reg(Reg::Esi), ", "addr.reg(Reg::Edi), addr.reg(Reg::Ecx));"].concat(), "let (si, di, cx) = (RegRef::full(Reg::Esi), RegRef::full(Reg::Edi), RegRef::full(Reg::Ecx));"));
}

/// 自己試験: LOOP が ECX を数える。
fn wide_loop(repo: &mut Repo) {
    repo.edit(EXECUTE, |text| text.replace(&["let counter = ", "addr.reg(Reg::Ecx);"].concat(), "let counter = RegRef::full(Reg::Ecx);"));
}

/// 自己試験: Guest SSA が回さない。
fn unwrapped_lift(repo: &mut Repo) {
    repo.edit(LIFT, |text| text.replace(&["self.wrap(sum, ", "mem.addr)\n    }"].concat(), "sum\n    }"));
}

/// 自己試験: baseline の翻訳が回さない。
fn unwrapped_emit(repo: &mut Repo) {
    repo.edit(EMIT, |text| text.replace(&["        self.wrap(", "mem.addr);\n    }"].concat(), "    }"));
}

/// 自己試験: 翻訳した BT が進んだ先を回さない。
fn unwrapped_bit(repo: &mut Repo) {
    repo.edit(EMIT_BIT, |text| text.replace(&["if mem.addr == ", "AddrSize::A16 {"].concat(), "if false {"));
}

/// 自己試験: 翻訳した文字列命令が 32 ビットのレジスタを使う。
fn wide_emit_string(repo: &mut Repo) {
    repo.edit(EMIT_STRING, |text| text.replace(&["let (si, di, cx) = (addr.reg(Reg::Esi), ", "addr.reg(Reg::Edi), addr.reg(Reg::Ecx));"].concat(), "let (si, di, cx) = (RegRef::full(Reg::Esi), RegRef::full(Reg::Edi), RegRef::full(Reg::Ecx));"));
}

/// 自己試験: 差分試験が 0x67 を選ばない。
fn unsampled(repo: &mut Repo) {
    repo.edit(DIFFERENTIAL, |text| text.replace(&["instruction_bytes(rng, &[0x66, ", "0x67, "].concat(), "instruction_bytes(rng, &[0x66, "));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 9] = [refused, unwrapped_exec, wide_string, wide_loop, unwrapped_lift, unwrapped_emit, unwrapped_bit, wide_emit_string, unsampled];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "addr16",
    kind: crate::Kind::Pin,
    about: "0x67 (16 ビットの番地) を解読し、参照実行器・Guest SSA・翻訳がどれも実効アドレスを 2^16 で回し、文字列命令・LOOP は SI・DI・CX を使い、差分試験が 0x67 を選ぶ",
    check: addr16,
    breaks: &BREAKS,
};
