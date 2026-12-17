//! 最適化の段の SSE のパックの計算 (Wasm の SIMD の v128) の約束。
//!
//! - SSE の MINPS・MAXPD などは、比べて偽 (NaN と、0 どうし) なら二つ目のオペランドを返す。Wasm の `f32x4.min`・
//!   `f64x2.max` などは NaN を広め、-0 を +0 より小さいとするので値が違う。オペランドを入れ替えた `pmin`・`pmax`
//!   だけを使う (min-max)。
//! - relaxed SIMD の命令は結果がホストの CPU ごとに違ってよい命令なので、参照実行器と同じ値にならない。使わない
//!   (relaxed)。
//! - どれかの欄が例外のフラグを変えうるなら、全ての欄の条件を `all_true` で確かめて命令の前の状態で参照実行器へ
//!   抜ける。外すと非正規化数・NaN・溢れの欄を Wasm で計算し、MXCSR のフラグを立てない (all-lanes)。
//! - パックの計算の結果は v128 の写しにだけ置き、半分の局所変数へは使う作用の前と周の終わりに戻し、抜け道は写しから
//!   書く。どれかを外すと、半分を読む作用・次の周・抜けた後のホストが古い XMM を読む (lazy-halves)。
//! - wasmi は `simd` の機能でだけ v128 の module を読める。外すとパックの計算のあるブロックが全て読み込めない
//!   (wasmi-simd)。

use crate::{Repo, Report, Rule};

const PACKED: &str = "crates/sake-wasm/src/tier/effect/packed.rs";
const TIER: &str = "crates/sake-wasm/src/tier.rs";
const EFFECT: &str = "crates/sake-wasm/src/tier/effect.rs";
const GUARD: &str = "crates/sake-wasm/src/tier/effect/guard.rs";
const XMM: &str = "crates/sake-wasm/src/tier/xmm.rs";
const CARGO: &str = "Cargo.toml";
/// 調べる道筋 (最適化の段とその他の Wasm を作る所)。
const WASM: &str = "crates/sake-wasm/src/";

/// 使ってはならない Wasm の命令 (名前の断片) と、使ったときに起きる誤り。
const FORBIDDEN: [(&str, &str); 8] = [
    ("Instruction::F32x4Min", "NaN と 0 どうしで SSE の MIN と違う値になる。オペランドを入れ替えた F32x4PMin を使う (min-max)"),
    ("Instruction::F32x4Max", "NaN と 0 どうしで SSE の MAX と違う値になる。オペランドを入れ替えた F32x4PMax を使う (min-max)"),
    ("Instruction::F64x2Min", "NaN と 0 どうしで SSE の MIN と違う値になる。オペランドを入れ替えた F64x2PMin を使う (min-max)"),
    ("Instruction::F64x2Max", "NaN と 0 どうしで SSE の MAX と違う値になる。オペランドを入れ替えた F64x2PMax を使う (min-max)"),
    ("x4Relaxed", "relaxed SIMD はホストの CPU ごとに結果が違い、参照実行器と同じ値にならない (relaxed)"),
    ("x2Relaxed", "relaxed SIMD はホストの CPU ごとに結果が違い、参照実行器と同じ値にならない (relaxed)"),
    ("x8Relaxed", "relaxed SIMD はホストの CPU ごとに結果が違い、参照実行器と同じ値にならない (relaxed)"),
    ("x16Relaxed", "relaxed SIMD はホストの CPU ごとに結果が違い、参照実行器と同じ値にならない (relaxed)"),
];

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 8] = [
    (GUARD, "            Shape::Packed(Size::Single) => self.op(Instruction::I32x4AllTrue),\n            Shape::Packed(Size::Double) => self.op(Instruction::I64x2AllTrue),\n        }\n        self.op(Instruction::I32Eqz);\n        self.exit_if(before, step, Code::Interpret);", "どれかの欄が例外のフラグを変えうるのに Wasm で計算し、MXCSR のフラグを立てない (all-lanes)"),
    (PACKED, "        self.guard(Shape::Packed(size), op, Operands { a, b, r, a_known, b_known, same }, before, step);", "パックの計算の番人を作らず、例外のフラグを変えうる欄も Wasm で計算する (all-lanes)"),
    (PACKED, "Operation::Swapped(Instruction::F32x4PMin)", "SSE の MINPS を pmin(二つ目, 一つ目) で計算しない (min-max)"),
    (PACKED, "        self.vec_stale |= mark;", "パックの計算の結果が写しにだけあることを記さず、半分を読む作用が古い値を読む (lazy-halves)"),
    (EFFECT, "        self.settle_halves(k, effect);\n        match effect {", "半分を使う作用の前に写しから半分へ戻さず、古い XMM を読む (lazy-halves)"),
    (TIER, "    tier.settle_mask(u16::MAX);\n    tier.advance(&times, u32::MAX);", "周の終わりに写しから半分へ戻さず、次の周が古い XMM を読む (lazy-halves)"),
    (XMM, "                match self.stale_vector(half) {", "抜け道が写しの新しい XMM を半分の局所変数 (古い値) から書く (lazy-halves)"),
    (CARGO, "wasmi = { version = \"2.0\", features = [\"simd\"] }", "wasmi が v128 の module を読めず、パックの計算のあるブロックが読み込めない (wasmi-simd)"),
];

/// パックの計算の約束。
fn packed_simd(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
    for (path, text) in repo.under(WASM, ".rs") {
        for (line, content) in (1usize..).zip(text.lines()) {
            for (needle, why) in FORBIDDEN {
                if content.contains(needle) {
                    report.add(path, line, format!("`{needle}` を使っている: {why}"));
                }
            }
        }
    }
}

/// 自己試験の壊し方。
const BREAKS: [fn(&mut Repo); 8] = [wasm_min, relaxed, no_all_lanes, unguarded, unmarked_stale, unsettled, unsettled_loop, no_simd_feature];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "packed-simd",
    kind: crate::Kind::Pin,
    about: "最適化の段の SSE のパックの計算: MIN・MAX は pmin・pmax、relaxed SIMD を使わず、全ての欄の条件を確かめて抜け、結果を写しにだけ置くなら使う前と周の終わりに半分へ戻して抜け道は写しから書き、wasmi は simd の機能で読む",
    check: packed_simd,
    breaks: &BREAKS,
};

/// 自己試験: MINPS を Wasm の f32x4.min で計算する。
fn wasm_min(repo: &mut Repo) {
    repo.edit(PACKED, |text| text.replace(&["Operation::Swapped(Instruction::", "F32x4PMin)"].concat(), &["Operation::Binary(Instruction::F32x4", "Min)"].concat()));
}

/// 自己試験: relaxed SIMD の積和を使う。
fn relaxed(repo: &mut Repo) {
    repo.append(PACKED, &["const _: Instruction<'static> = Instruction::F32x4", "RelaxedMadd;"].concat());
}

/// 自己試験: パックの番人が全ての欄を確かめず、一つ目の欄だけを見る。
fn no_all_lanes(repo: &mut Repo) {
    repo.edit(GUARD, |text| text.replace(&["            Shape::Packed(Size::Single) => self.op(Instruction::", "I32x4AllTrue),"].concat(), "            Shape::Packed(Size::Single) => self.op(Instruction::I32x4ExtractLane(0)),"));
}

/// 自己試験: パックの計算が番人を作らない。
fn unguarded(repo: &mut Repo) {
    repo.edit(PACKED, |text| text.replace(&["        self.guard(Shape::Packed(size), op, ", "Operands { a, b, r, a_known, b_known, same }, before, step);\n"].concat(), ""));
}

/// 自己試験: 結果が写しにだけあることを記さない。
fn unmarked_stale(repo: &mut Repo) {
    repo.edit(PACKED, |text| text.replace(&["        self.vec_", "stale |= mark;\n"].concat(), ""));
}

/// 自己試験: 作用の前に写しから半分へ戻さない。
fn unsettled(repo: &mut Repo) {
    repo.edit(EFFECT, |text| text.replace(&["        self.settle_", "halves(k, effect);\n"].concat(), ""));
}

/// 自己試験: 周の終わりに写しから半分へ戻さない。
fn unsettled_loop(repo: &mut Repo) {
    repo.edit(TIER, |text| text.replace(&["    tier.settle_", "mask(u16::MAX);\n"].concat(), ""));
}

/// 自己試験: wasmi の simd の機能を外す。
fn no_simd_feature(repo: &mut Repo) {
    repo.edit(CARGO, |text| text.replace(&["wasmi = { version = \"2.0\", features = [\"", "simd\"] }"].concat(), "wasmi = \"2.0\""));
}
