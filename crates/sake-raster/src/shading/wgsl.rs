//! 読んだシェーダー ([`Recipe`]) を、CPU の実行 (`run.rs`) と同じ手順の WGSL に書き直す。
//!
//! 一つの呼び出しが 2×2 の画素の組 (四つの並び) を進める。レジスタの要素は `vec4<u32>` で、要素の一つが一つの並びである。
//! 分岐と繰り返しは `run.rs` と同じ、続いている並びの覆いで表す。そのため標本の段の座標の差は、GPU の微分に頼らず、
//! 組の中の並びの差で求まる。
//!
//! 生成する部分は、呼ぶ側が次を足して一つのモジュールにする。
//! - `fn sample(view: u32, sampler: u32, at: Reg, given: bool, level: vec4<u32>) -> Reg`
//! - `inputs` に値を置いて `shade()` を呼び、`outputs`・`depth`・`kept` を読む入口。

mod expressions;
mod writer;

use self::writer::{File, Writer};

use core::fmt::Write as _;

use sake_num::{Absent, OrAbsent as _};

use super::program::{Binary, Moved, PARTS, Place, Read, Recipe, Lod, Sample, Stage, Step, Unary, Value, Write, Exit};
use super::run::{MOST_ROUNDS, inner, word, operands};

pub mod bindings;
pub mod draw;
pub mod merging;

/// 標本の関数 `sample` と、それが読むバッファの宣言。`translate` の後ろに足す。
pub const TEXTURE: &str = concat!(include_str!("wgsl/texture.wgsl"), include_str!("wgsl/level.wgsl"), include_str!("wgsl/cube.wgsl"));

/// 深さとステンシルの試しと混ぜの WGSL。[`translate`] の答えの後に続ける。
pub const OUTPUT: &str = include_str!("wgsl/output.wgsl");

/// どのシェーダーにも共通の宣言と補助の関数。
const COMMON: &str = include_str!("wgsl/common.wgsl");

/// 段の定数のバッファを置く組の番号。
///
/// # 契約
/// - 後: 頂点は 0、画素は 1、計算は 2 @test(every_step_becomes_valid_wgsl)
#[must_use]
pub(super) const fn group(stage: Stage) -> u32 {
    match stage {
        Stage::Vertex => 0,
        Stage::Pixel => 1,
        Stage::Compute => 2,
    }
}

/// シェーダー `code` の宣言と `shade()`。
///
/// # 契約
/// - 後: 呼ぶ側の `sample` と入口を足すと、検査に通るモジュールになる @test(every_step_becomes_valid_wgsl)
#[must_use]
pub fn translate(code: &Recipe) -> String {
    let mut made = Writer { code, text: String::from(COMMON), open: Vec::new(), next: 0 };
    made.declarations();
    made.body();
    made.text
}

/// 引数一つの命令の式。
///
/// # 契約
/// - 後: `common.wgsl` の、命令に当たる関数の呼び出し @test(every_step_becomes_valid_wgsl)
fn unary(op: Unary, a: &str) -> String {
    let name = match op {
        Unary::Move => return String::from(a),
        Unary::Not => return format!("~({a})"),
        Unary::Negate => return format!("(vec4<u32>() - {a})"),
        Unary::Exp => "exponent",
        Unary::Fraction => "fraction",
        Unary::ToInt => "to_int",
        Unary::ToUint => "to_uint",
        Unary::FromInt => "from_int",
        Unary::FromUint => "from_uint",
        Unary::Log => "logarithm",
        Unary::Nearest => "nearest",
        Unary::Floor => "floored",
        Unary::Ceil => "ceiled",
        Unary::Trunc => "truncated",
        Unary::InverseRoot => "inverse_root",
        Unary::Root => "root",
        Unary::SlopeAcross => "slope_across",
        Unary::SlopeDown => "slope_down",
        Unary::Reciprocal => "reciprocal_of",
        Unary::ToHalf => "to_half",
        Unary::FromHalf => "from_half",
        Unary::CountBits => "countOneBits",
        Unary::FirstHigh => "first_high",
        Unary::FirstLow => "firstTrailingBit",
        Unary::FirstHighSigned => "first_high_signed",
        Unary::ReverseBits => "reverseBits",
        Unary::SlopeAcrossFine => "slope_across_fine",
        Unary::SlopeDownFine => "slope_down_fine",
    };
    format!("{name}({a})")
}

/// 引数二つの命令の式。
///
/// # 契約
/// - 後: `common.wgsl` の関数の呼び出しか、整数の演算子 @test(every_step_becomes_valid_wgsl)
fn binary(op: Binary, a: &str, b: &str) -> String {
    let name = match op {
        Binary::And => return format!("(({a}) & ({b}))"),
        Binary::Or => return format!("(({a}) | ({b}))"),
        Binary::Xor => return format!("(({a}) ^ ({b}))"),
        Binary::AddInt => return format!("(({a}) + ({b}))"),
        Binary::SubtractInt => return format!("(({a}) - ({b}))"),
        Binary::EqualInt => return format!("truth(({a}) == ({b}))"),
        Binary::UnequalInt => return format!("truth(({a}) != ({b}))"),
        Binary::LessUint => return format!("truth(({a}) < ({b}))"),
        Binary::MinUint => return format!("min({a}, {b})"),
        Binary::MaxUint => return format!("max({a}, {b})"),
        Binary::AtLeastUint => return format!("truth(({a}) >= ({b}))"),
        Binary::Left => return format!("(({a}) << (({b}) & vec4<u32>(31u)))"),
        Binary::RightUint => return format!("(({a}) >> (({b}) & vec4<u32>(31u)))"),
        Binary::Add => "added",
        Binary::Mul => "multiplied",
        Binary::Div => "divided",
        Binary::Min => "smaller",
        Binary::Max => "larger",
        Binary::Equal => "equal",
        Binary::Unequal => "unequal",
        Binary::Less => "less",
        Binary::AtLeast => "at_least",
        Binary::LessInt => "less_int",
        Binary::AtLeastInt => "at_least_int",
        Binary::MinInt => "smaller_int",
        Binary::MaxInt => "larger_int",
        Binary::Right => "shifted",
    };
    format!("{name}({a}, {b})")
}

#[cfg(test)]
mod tests;
