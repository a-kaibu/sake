//! 逆アセンブルの文の中の数。

use super::opcodes::Numbers;

/// 無限大と非数の、`%f` の形の字。`fraction` は仮数を上に詰めた 64 ビット。
///
/// # 契約
/// - 後: 小数 6 桁に切った Visual C++ の昔の書き方。仮数が 0 なら無限大、一番上のビットが立てば静かな非数 (そのビットだけの負の値は IND)、他は SNAN @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの組でも
#[flux_rs::spec(fn(bool, u64) -> &str)]
const fn special(negative: bool, fraction: u64) -> &'static str {
    match (negative, fraction) {
        (false, 0) => "1.#INF00",
        (true, 0) => "-1.#INF00",
        (true, QUIET) => "-1.#IND00",
        (false, QUIET..) => "1.#QNAN0",
        (true, QUIET..) => "-1.#QNAN0",
        (false, _) => "1.#SNAN0",
        (true, _) => "-1.#SNAN0",
    }
}

/// 静かな非数の、上に詰めた仮数のビット。
const QUIET: u64 = 1 << 63;

/// 倍精度の値 `bits` の `%f` の形。
///
/// # 契約
/// - 後: 小数 6 桁へ、値のちょうど半分は偶数へ丸めた 10 進。無限大と非数は [`special`] @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの形でも
#[flux_rs::spec(fn(u64) -> String)]
pub(super) fn double(bits: u64) -> String {
    let value = f64::from_bits(bits);
    if value.is_finite() { format!("{value:.6}") } else { special(value.is_sign_negative(), bits << 12).to_owned() }
}

/// 単精度の値 `bits` の `%f` の形。
///
/// # 契約
/// - 後: 倍精度に広げた値の [`double`]。広げると非数は静かになる @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの形でも
#[flux_rs::spec(fn(u32) -> String)]
pub(super) fn single(bits: u32) -> String {
    let value = f32::from_bits(bits);
    let fraction = u64::from(bits << 9) << 32;
    let fraction = if fraction == 0 { 0 } else { fraction | QUIET };
    if value.is_finite() { format!("{value:.6}") } else { special(value.is_sign_negative(), fraction).to_owned() }
}

/// 10 進で書く整数の絶対値の上限。
const SMALL: u32 = 10_000;

/// 小さい整数の 10 進。
///
/// # 契約
/// - 拒む: 絶対値が [`SMALL`] を超えれば `None` @test(sake::guests d3dasm::the_default_host_matches_windows)
/// - 後: 符号の付いた 10 進
///
/// 篩型で絞らない: 値はどれでも (大きい値を拒むのが仕事)
#[flux_rs::spec(fn(u32) -> Option<String>)]
fn small(value: u32) -> Option<String> {
    let signed = value.cast_signed();
    if signed.unsigned_abs() <= SMALL { Some(signed.to_string()) } else { None }
}

/// 即値 `value` の、書き方 `numbers` での字。
///
/// # 契約
/// - 後: `hex` なら 8 桁の 16 進。整数は小さければ 10 進、他は 16 進。形から選ぶなら、小さい整数、指数が両端なら 16 進、他は小数 @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(Numbers, bool, u32) -> String)]
pub(super) fn number(numbers: Numbers, hex: bool, value: u32) -> String {
    let edge = matches!(value >> 23 & 0xFF, 0 | 0xFF) && value << 1 != 0;
    let found = match numbers {
        Numbers::Float => Some(single(value)),
        Numbers::Int => small(value),
        Numbers::Guess => if edge || value == 0 { small(value) } else { Some(single(value)) },
    };
    found.filter(|_| !hex).unwrap_or_else(|| format!("0x{value:08x}"))
}

/// 1 語をそのままの整数で書いた字 (`%d`)。
///
/// # 契約
/// - 後: 符号の付いた 10 進 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(u32) -> String)]
pub(super) fn decimal(value: u32) -> String {
    value.cast_signed().to_string()
}
