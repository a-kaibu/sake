//! 5 ビットと 6 ビットずつの色の絵への塗り。
//!
//! 捨てるビットを、4 × 4 の表で散らしてから切り捨てる。表の位置は描く先の原点と、続く画素の不透明さの並びで決まり、透明な画素を書くかは
//! 画素の番地で決まる (x86 の 8 バイトごとの計算)。

#[cfg(kani)]
mod proofs;

use crate::paint::cover::Strip;
use crate::paint::row::Scattered;
use sake_num::{Absent, OrAbsent as _};
use sake_num::{host_len, len64};
use crate::pixel::format::PixelFormat;
use crate::pixel::spot::{pixel, set_pixel};
use crate::paint::mix::{deep_over, low_word, recast};

/// 散らす表 (1/8 段)。
const SPREAD: [[u8; 4]; 4] = [[0, 4, 1, 5], [6, 2, 7, 3], [1, 5, 0, 4], [7, 3, 6, 2]];

/// 画素の不透明さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cover {
    /// 透明 (不透明度 0)。
    Clear,
    /// 半透明。
    Partial,
    /// 不透明 (不透明度 255)。
    Opaque,
}

/// 色 `color` の不透明さ。
const fn cover(color: u32) -> Cover {
    match color >> 24 {
        0 => Cover::Clear,
        255.. => Cover::Opaque,
        _ => Cover::Partial,
    }
}

/// 8 ビットの値 `value` を、散らす段 `step` で `bits` ビットにする。
///
/// # 契約
/// - 後: 捨てるビットの 1/8 段ずつを足し、255 で止めてから切り捨てた値 @kani(gdiplus_spread_steps)
///
/// 篩型で絞らない: ビットの数は 5 と 6 だけ
const fn spread(value: u8, step: u8, bits: u8) -> u8 {
    if bits == 6 { value.saturating_add(step >> 1) >> 2 } else { value.saturating_add(step) >> 3 }
}

/// 表の列 `column`、行 `line` で散らした、並び `format` の画素。
///
/// # 契約
/// - 後: 緑は [`PixelFormat::Rgb565`] で 6 ビット、他は 5 ビット @test(sake::guests gdipdith::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は 4 で割った余りだけを使う
fn scattered(format: PixelFormat, color: u32, (column, line): (u32, u32)) -> u64 {
    let [blue, green, red, _] = color.to_le_bytes();
    let step = SPREAD.get(host_len(line & 3)).and_then(|row| row.get(host_len(column & 3))).copied().absent(Absent::PastEnd, 0);
    let (middle, above) = if format == PixelFormat::Rgb565 { (6, 11) } else { (5, 10) };
    u64::from(spread(red, step, 5)) << above | u64::from(spread(green, step, middle)) << 5 | u64::from(spread(blue, step, 5))
}

/// 並び `format` の画素 `value` の、下のビットを 0 にした 8 ビットずつの色。
///
/// # 契約
/// - 後: 青・緑・赤と、不透明度 0 @test(sake::guests gdipdith::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画素の値はどの値でも
fn coarse_color(format: PixelFormat, value: u64) -> u32 {
    let kept = if format == PixelFormat::Rgb565 { 0x00f8_fcf8 } else { 0x00f8_f8f8 };
    low_word(recast(format, PixelFormat::Argb32, value)) & kept
}

/// 不透明度を掛けた色 `source` を、不透明な色 `under` に重ねる。
///
/// # 契約
/// - 後: 残りの不透明度を掛けて 256 で割った近似 ((t + t / 256) / 256) との和を、255 で止めた値 @kani(gdiplus_spread_steps)
///
/// 篩型で絞らない: 色はどの値でも
fn laid_coarse(source: u32, under: u32) -> u32 {
    let ([b, g, r, alpha], [blue, green, red, _]) = (source.to_le_bytes(), under.to_le_bytes());
    let left = u32::from(u8::MAX.wrapping_sub(alpha));
    let over = |value: u8, under: u8| {
        let product = u32::from(under).wrapping_mul(left);
        let [_, high, ..] = product.wrapping_add(product >> 8).to_le_bytes();
        value.saturating_add(high)
    };
    u32::from_le_bytes([over(b, blue), over(g, green), over(r, red), 0])
}

/// 行の色 `colors` の `at` 番目の画素を書くか。行の始めの画素の番地は `address`。
///
/// # 契約
/// - 後: 番地が 8 の倍数になるまでは、透明でない画素。そこから 2 画素の組ごとに、どちらかが半透明なら両方、他は透明でない画素 @kani(gdiplus_drawn_pairs) @test(sake::guests gdipdith::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はゲストの値でどの値でも
fn drawn(colors: &[u32], address: u32, at: usize) -> bool {
    let visible = colors.get(at).is_some_and(|color| cover(*color) != Cover::Clear);
    let lead = host_len(address.wrapping_neg() % 8 / 2);
    let paired = at.checked_sub(lead).and_then(|place| colors.get(lead.saturating_add(place ^ 1)));
    visible || paired.is_some_and(|color| cover(*color) == Cover::Partial)
}

/// `len` 画素の並びの `at` 番目の画素の、散らす表の列。並びの始めの列は `first`。
///
/// # 契約
/// - 後: `first` から 1 ずつ進む。画素の数が奇数の並びの終わりの画素は `first` + 2 @kani(gdiplus_scattered_runs)
///
/// 篩型で絞らない: 列は 32 ビットで回り、4 で割った余りだけを使う
const fn run_column(len: u32, at: u32, first: u32) -> u32 {
    let last = len % 2 == 1 && at.wrapping_add(1) == len;
    first.wrapping_add(if last { 2 } else { at })
}

/// 行の色 `colors` の、光の強さで混ぜるときの散らす表の列。行の始めの画素の列は `first`。
///
/// # 契約
/// - 後: 不透明さの続く画素の並びごとに `first` から数え直す。画素の数が奇数の並びの終わりの画素は `first` + 2 @test(sake::guests gdipdith::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列は 32 ビットで回り、4 で割った余りだけを使う
fn run_columns(colors: &[u32], first: u32) -> Vec<u32> {
    let mut columns = Vec::with_capacity(colors.len());
    let mut rest = colors;
    while let Some(head) = rest.first() {
        let len = rest.iter().take_while(|color| cover(**color) == cover(*head)).count();
        let count = low_word(len64(len));
        columns.extend((0..count).map(|at| run_column(count, at, first)));
        rest = rest.get(len..).absent_default(Absent::PastEnd);
    }
    columns
}

/// 並び `format` の行 `row` の、塗る数 `counts` が 0 でない画素を、不透明度を掛けた色 `colors` を散らした値で置き換える。行の始めの画素の散らす表の位置は `corner`。
///
/// # 契約
/// - 拒む: 行が短ければ `None`
/// - 後: 塗る画素は下の画素を混ぜない [`scattered`]、他は変えない @test(a_copy_scatters_only_what_is_painted)
/// - 変える: row
/// - 失敗: 変えうる row — 短い行の終わりまで書く
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(PixelFormat, &mut [u8], (&[u32], &Strip), Scattered) -> Option<()>)]
pub fn scatter_copy(format: PixelFormat, row: &mut [u8], (colors, strip): (&[u32], &Strip), at: Scattered) -> Option<()> {
    let (column, line) = at.phase();
    for ((index, color), (column, count)) in (0u32..).zip(colors).zip((column & 3..).zip(&strip.counts)) {
        if *count > 0 {
            set_pixel(format, row, index, scattered(format, *color, (column, line)))?;
        }
    }
    Some(())
}

/// 並び `format` の行 `row` に、不透明度を掛けた色 `colors` を重ねる。行の始めの画素の番地は `address`、散らす表の位置は `corner`。光の強さで混ぜるなら `gamma`。
///
/// # 契約
/// - 拒む: 行が色より短ければ `None`
/// - 後: 書く画素を、散らして切り捨てた色にする @test(sake::guests gdipdith::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows)
/// - 変える: row
/// - 失敗: 変えうる row — 短い行の終わりまで書く
///
/// 篩型で絞らない: 位置と番地はどの値でも
#[flux_rs::spec(fn(PixelFormat, bool, &mut [u8], &[u32], (u32, (u32, u32))) -> Option<()>)]
pub fn scatter_row(format: PixelFormat, gamma: bool, row: &mut [u8], colors: &[u32], (address, (column, line)): (u32, (u32, u32))) -> Option<()> {
    let columns = if gamma { run_columns(colors, column & 3) } else { (column & 3..).take(colors.len()).collect() };
    for ((index, color), column) in (0u32..).zip(colors).zip(columns) {
        let written = if gamma { cover(*color) != Cover::Clear } else { drawn(colors, address, host_len(index)) };
        if written {
            let value = pixel(format, row, index)?;
            let mixed = if gamma {
                low_word(deep_over(PixelFormat::Argb32, *color, recast(format, PixelFormat::Argb32, value)))
            } else {
                laid_coarse(*color, coarse_color(format, value))
            };
            set_pixel(format, row, index, scattered(format, mixed, (column, line)))?;
        }
    }
    Some(())
}
