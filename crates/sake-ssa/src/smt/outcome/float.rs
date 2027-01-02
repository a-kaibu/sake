//! 浮動小数の演算の結果を式にする。

use alloc::string::String;
use core::fmt::Write;
use crate::ir::{Float, Value, Vector};
use super::{FLOAT_FUNCTIONS, float_code, xmm_index};

/// XMM `dst` の最下位の欄 (大きさ `size`) だけを書く作用 `k` の後の (メモリ、XMM、MXCSR) の式 (`m`・`x` は作用の前)。
pub(super) fn low_written(p: char, k: usize, (m, x): (String, &str), dst: u8, size: sake_cpu::ieee::Size) -> (String, String, String) {
    let low = alloc::format!("(store {x} {} {p}flo{k})", xmm_index(dst, 0));
    let written = match size {
        sake_cpu::ieee::Size::Single => low,
        sake_cpu::ieee::Size::Double => alloc::format!("(store {low} {} {p}fhi{k})", xmm_index(dst, 1)),
    };
    (m, written, alloc::format!("{p}fmx{k}"))
}

/// 作用 `k` の SSE の浮動小数点の作用 `float` の未解釈の関数の値を、名前の頭 `p` で `out` の末尾へ書く (`x`・`mx` は作用の前の XMM と
/// MXCSR の名前。値の名前は頭 `p` と番号)。
///
/// # 契約
/// - 拒む: `out` へ書けなければ、その誤り
/// - 後: 成否・結果の下位と上位の欄・後の MXCSR の定義 (パックは上位の組の結果も) を `out` の末尾へ書く @test(outcome_finds_a_wrong_sse_transformation_in_shard_0)
/// - 失敗: 変えうる out — 途中まで書いた問い。outcome は失敗のとき問いを捨てる
#[flux_rs::spec(fn(&mut String, char, usize, (&str, &str), Float) -> core::fmt::Result)]
pub(super) fn float_definitions(out: &mut String, p: char, k: usize, (x, mx): (&str, &str), float: Float) -> core::fmt::Result {
    let v = |value: Value| alloc::format!("{p}{}", value.0);
    // 未解釈の関数の入力: (種類の番号、一つ目の下位二つの欄、二つ目の二つの値、MXCSR)。
    let lane = |xmm: u8, at: u8| alloc::format!("(select {x} {})", xmm_index(xmm, at));
    let zero = String::from("#x00000000");
    let code = float_code(float);
    let operands = match float {
        Float::Scalar { dst, low, high, op: _, size: _ } | Float::Resize { dst, low, high, from: _ } => Some(([lane(dst, 0), lane(dst, 1)], [v(low), v(high)])),
        Float::FromInt { dst, value, size: _ } => Some(([lane(dst, 0), lane(dst, 1)], [v(value), zero])),
        Float::ToInt { low, high, size: _, fraction: _ } | Float::ToIntPair { values: [low, high], fraction: _, upper: _ } => Some(([zero.clone(), zero], [v(low), v(high)])),
        // 128 ビットの演算: 整数の演算は必ず成功して MXCSR を読まず変えず、変換は一つ目を読まない。
        Float::Vector { op, dst, src } => {
            let convert = matches!(op, Vector::Convert(_));
            let [a0, a1, a2, a3] = [0, 1, 2, 3].map(|at| if convert { zero.clone() } else { lane(dst, at) });
            let [b0, b1, b2, b3] = src.map(v);
            let args = alloc::format!("#x{code:04x} {a0} {a1} {a2} {a3} {b0} {b1} {b2} {b3} {}", if convert { mx } else { &zero });
            if convert {
                writeln!(out, "(define-fun {p}fok{k} () Bool (vok {args}))\n(define-fun {p}fmx{k} () (_ BitVec 32) (vmx {args}))")?;
            } else {
                writeln!(out, "(define-fun {p}fok{k} () Bool true)\n(define-fun {p}fmx{k} () (_ BitVec 32) {mx})")?;
            }
            for (name, function) in [("flo", "vl0"), ("fhi", "vl1"), ("flou", "vl2"), ("fhiu", "vl3")] {
                writeln!(out, "(define-fun {p}{name}{k} () (_ BitVec 32) ({function} {args}))")?;
            }
            None
        }
        Float::CompareFlags { a, low, high, size: _, signaling: _ } => Some(([lane(a, 0), lane(a, 1)], [v(low), v(high)])),
        // シフト: 必ず成功し、MXCSR を読まず変えない。半分ごとの値は、その半分と量だけの関数。
        Float::Shift { dst, count: [low, high], op: _, lane: _ } => {
            writeln!(out, "(define-fun {p}fok{k} () Bool true)\n(define-fun {p}fmx{k} () (_ BitVec 32) {mx})")?;
            for (name, half, first) in [("flo", "", 0), ("fhi", "", 0), ("flo", "u", 2), ("fhi", "u", 2)] {
                writeln!(out, "(define-fun {p}{name}{half}{k} () (_ BitVec 32) ({name} #x{code:04x} {} {} {} {} {zero}))", lane(dst, first), lane(dst, first | 1), v(low), v(high))?;
            }
            None
        }
        // CVTDQ2PD: 必ず成功し、MXCSR に依らず変えない。半分ごとの値は整数だけの関数。
        Float::FromInts { dst: _, values: [low, high] } => {
            writeln!(out, "(define-fun {p}fok{k} () Bool true)\n(define-fun {p}fmx{k} () (_ BitVec 32) {mx})")?;
            for (name, half, value) in [("flo", "", low), ("fhi", "", low), ("flo", "u", high), ("fhi", "u", high)] {
                writeln!(out, "(define-fun {p}{name}{half}{k} () (_ BitVec 32) ({name} #x{code:04x} {zero} {zero} {} {zero} {zero}))", v(value))?;
            }
            None
        }
        // パック: 下位の 64 ビットの組に関数を当てた後の MXCSR で上位の組に当てる。成否は両方、結果は組ごと。
        Float::Packed { dst, src: [s0, s1, s2, s3], op: _, size: _ } => {
            let low = alloc::format!("#x{code:04x} {} {} {} {} {mx}", lane(dst, 0), lane(dst, 1), v(s0), v(s1));
            writeln!(out, "(define-fun {p}fmxa{k} () (_ BitVec 32) (fmx {low}))")?;
            let high = alloc::format!("#x{code:04x} {} {} {} {} {p}fmxa{k}", lane(dst, 2), lane(dst, 3), v(s2), v(s3));
            writeln!(out, "(define-fun {p}fok{k} () Bool (and (fok {low}) (fok {high})))")?;
            for (name, args) in [("flo", &low), ("fhi", &low), ("fmx", &high)] {
                writeln!(out, "(define-fun {p}{name}{k} () (_ BitVec 32) ({name} {args}))")?;
            }
            for (name, args) in [("flo", &high), ("fhi", &high)] {
                writeln!(out, "(define-fun {p}{name}u{k} () (_ BitVec 32) ({name} {args}))")?;
            }
            None
        }
    };
    if let Some(([f0, f1], [s0, s1])) = operands {
        let args = alloc::format!("#x{code:04x} {f0} {f1} {s0} {s1} {mx}");
        for (name, sort) in FLOAT_FUNCTIONS {
            writeln!(out, "(define-fun {p}{name}{k} () {sort} ({name} {args}))")?;
        }
    }
    Ok(())
}
