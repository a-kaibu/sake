//! 最適化の段の SSE のパックの計算 (Wasm の SIMD の v128) で使ってはならない命令。
//!
//! 全ての欄の番人・半分の局所変数と写しの戻し方・wasmi の simd の機能は、差分試験が守る (docs/guards.toml の
//! packed-simd)。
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

/// SSE と値の違う Wasm の SIMD の命令を使わない。
fn packed_simd(repo: &Repo, report: &mut Report) {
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
const BREAKS: [fn(&mut Repo); 2] = [wasm_min, relaxed];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "simd-exact",
    kind: crate::Kind::Structure,
    about: "Wasm を作る所 (crates/sake-wasm) は SSE と値の違う SIMD の命令 (NaN と 0 どうしで違う min・max、ホストごとに結果の違う relaxed SIMD) を使わない",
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

