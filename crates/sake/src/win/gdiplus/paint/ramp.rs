//! 線のグラデーションの筆の色。
//!
//! 一周を 2 の冪の数に分けた色の表を作り、画素ごとに 16.16 の整数で進んで、隣り合う二つの色を 1/256 の段で混ぜる。x86 は表の色を 16 ビットの
//! 組で持ち、係数のせいで 0 から 255 を外れた値が隣の色へ漏れる。

#[cfg(kani)]
mod proofs;

use std::ops::Range;

use sake_cpu::alu::low32;

use crate::guest::{host_len, len64};
use crate::win::gdiplus::brush::blend::Blend;
use crate::win::gdiplus::brush::line::Line;
use crate::win::gdiplus::image::convert::premultiplied;
use crate::win::gdiplus::matrix::{Matrix, Order};
use crate::win::gdiplus::real::{Real, light, raised, shown};

/// 色の成分: 青・緑・赤・不透明度。
type Tint = [Real; 4];
/// 表の一つの色。16 ビットずつの青・緑・赤・不透明度。
type Entry = [u16; 4];

/// 255。
const FULL: Real = Real::from_bits(0x437f_0000);
/// 0.5。
const HALF: Real = Real::from_bits(0x3f00_0000);
/// 近いとされる差の境 (2^-23)。
const SLIP: Real = Real::from_bits(0x3400_0000);
/// 光の強さの表の終わりの番号 (1023)。
const LAST_LIGHT: Real = Real::from_bits(0x447f_c000);
/// 1023 / 255。
const LIGHT_STEP: Real = Real::from_bits(0x4080_6060);
/// 色の表が 128 個になる、長方形の幅と高さの和の境。
const FINE_SIDE: Real = Real::from_bits(0x4300_0000);
/// 色の表が 512 個になる、長方形の幅と高さの和の境。
const FINEST_SIDE: Real = Real::from_bits(0x4400_0000);
/// INT の最大の次の数 (2^31)。
const PAST_INT: Real = Real::from_bits(0x4f00_0000);

/// 色 `color` の、不透明度を掛けた成分。
///
/// # 契約
/// - 後: 不透明度 0 なら全て 0、255 なら掛けない。`gamma` なら、成分を光の強さに直してから掛ける @test(sake::guests gdipgrad::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色はゲストの値でどの値でも
#[flux_rs::spec(fn(u32, bool) -> Tint)]
fn tint(color: u32, gamma: bool) -> Tint {
    let [blue, green, red, alpha] = color.to_le_bytes();
    let whole = |value: u8| Real::from_int(i32::from(value));
    let part = |value: u8| {
        let value = if gamma { light(value) } else { whole(value) };
        match alpha {
            0 => Real::ZERO,
            255.. => value,
            1..255 => whole(alpha) / FULL * value,
        }
    };
    [part(blue), part(green), part(red), whole(alpha)]
}

/// 一周の中の位置 `place` の、終わりの色の割合。
///
/// # 契約
/// - 後: 一つの係数は、1 でない正の数なら位置をその数で冪乗した値で、他は位置のまま。並びは、位置を挟む二つの係数の間の値。同じ位置に二つあれば平均 @test(sake::guests gdipgrad::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は 0 から 1 で、係数はゲストの値でどの値でも
#[flux_rs::spec(fn(&[(Real, Real)], Real) -> Real)]
fn share(pairs: &[(Real, Real)], place: Real) -> Real {
    for (before, after) in pairs.iter().zip(pairs.iter().skip(1)) {
        if !SLIP.below(place - after.1) {
            let gap = after.1 - before.1;
            return if Real::ZERO.below(gap) { (place - before.1) / gap * (after.0 - before.0) + before.0 } else { (after.0 + before.0) * HALF };
        }
    }
    place
}

/// 一周の中の位置 `place` の、色の並び `pairs` の成分。
///
/// # 契約
/// - 後: 位置を挟む二つの色の間の値。同じ位置に二つあれば平均で、並びの終わりを過ぎれば終わりの色 @test(sake::guests gdipgrad::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は 0 から 1 で、色はゲストの値でどの値でも
#[flux_rs::spec(fn(&[(u32, Real)], Real, bool) -> Tint)]
fn chosen(pairs: &[(u32, Real)], place: Real, gamma: bool) -> Tint {
    for (before, after) in pairs.iter().zip(pairs.iter().skip(1)) {
        if !after.1.below(place) {
            let (gap, from, to) = (after.1 - before.1, tint(before.0, gamma), tint(after.0, gamma));
            let ratio = (place - before.1) / gap;
            let between = |from: Real, to: Real| if Real::ZERO.below(gap) { (to - from) * ratio + from } else { (to + from) * HALF };
            return paired(from, to, between);
        }
    }
    pairs.last().map_or([Real::ZERO; 4], |(color, _)| tint(*color, gamma))
}

/// 二つの色の成分ごとの、`mix` の答え。
///
/// # 契約
/// - 後: 同じ場所の成分どうしの答え
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn<F>(Tint, Tint, F) -> Tint)]
fn paired<F: Fn(Real, Real) -> Real>([blue, green, red, alpha]: Tint, [b, g, r, a]: Tint, mix: F) -> Tint {
    [mix(blue, b), mix(green, g), mix(red, r), mix(alpha, a)]
}

/// 整数に丸めた成分 (青・緑・赤・不透明度) を、二つずつ 32 ビットに詰めた色。
///
/// # 契約
/// - 後: 0 から 65535 の値はそのまま。青の上の 16 ビットは赤に、緑の上の 16 ビットは不透明度に重なる @kani(gdiplus_ramp_lanes)
///
/// 篩型で絞らない: 係数はゲストの値で、成分はどの値にもなる
#[flux_rs::spec(fn([u32; 4]) -> Entry)]
fn packed([blue, green, red, alpha]: [u32; 4]) -> Entry {
    let halves = |value: u32| {
        let [a, b, c, d] = value.to_le_bytes();
        (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))
    };
    let ((blue, red), (green, alpha)) = (halves(blue | red << 16), halves(green | alpha << 16));
    [blue, green, red, alpha]
}

/// 光の強さで混ぜた成分 `tint` の、見た目の明るさに戻した色。
///
/// # 契約
/// - 後: 不透明度は 0 から 255 で止める。成分は、不透明度で割って 1023 段の表を引き、不透明度を掛け直した値 @test(sake::guests gdipgrad::the_default_host_matches_windows)
///
/// 篩型で絞らない: 係数はゲストの値で、成分はどの値にもなる
#[flux_rs::spec(fn(Tint) -> Entry)]
fn dimmed([blue, green, red, share]: Tint) -> Entry {
    let within = |value: Real, most: i32| value.to_int().cast_signed().clamp(0, most).to_le_bytes();
    let [alpha, ..] = within(share, 255);
    let ratio = if alpha == u8::MAX { LIGHT_STEP } else { LAST_LIGHT / share };
    let part = |value: Real| {
        let [low, high, ..] = within(ratio * value, 1023);
        u16::from(premultiplied(shown(u16::from_le_bytes([low, high])), alpha))
    };
    [part(blue), part(green), part(red), u16::from(alpha)]
}

/// 線のグラデーションの、色の表と進み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ramp {
    /// 表の場所ごとの、始めの色と次の色。長さは 2 の冪。
    steps: Vec<(Entry, Entry)>,
    /// 画素が右へ一つ進むときの、表の位置の増え方 (16.16)。
    across: u32,
    /// 画素が下へ一つ進むときの、表の位置の増え方。
    down: u32,
    /// 左上の画素の、表の位置。
    start: u32,
}

/// 筆 `line` の一周の半分の、色の表の段の数。
///
/// # 契約
/// - 後: 混ぜ方の並びが三つまでなら 16。四つからは、長方形の幅と高さの和が 128 までなら 16、512 までなら 64、他は 256 @test(sake::guests gdipgrad::the_default_host_matches_windows)
///
/// 篩型で絞らない: 三つの値のどれかで、表を作る回数に使うだけ
#[flux_rs::spec(fn(&Line) -> i32)]
fn grain(line: &Line) -> i32 {
    let [_, _, width, height] = line.rect;
    let long = match &line.blend {
        Blend::One(_) => false,
        Blend::Factors(pairs) => pairs.len() > 3,
        Blend::Colors(pairs) => pairs.len() > 3,
    };
    let sides = width + height;
    if long && FINEST_SIDE.below(sides) {
        256
    } else if long && FINE_SIDE.below(sides) {
        64
    } else {
        16
    }
}

/// 筆 `line` の、`half` 段の片道の色の両端を含む並び。
///
/// # 契約
/// - 後: `half` + 1 個の色 @test(sake::guests gdipgrad::the_default_host_matches_windows)
///
/// 篩型で絞らない: 段の数は [`grain`] の三つの値だけ
#[flux_rs::spec(fn(&Line, i32) -> Vec<Entry>)]
fn shades(line: &Line, half: i32) -> Vec<Entry> {
    let gamma = line.gamma != 0;
    let [first, last] = line.colors.map(|color| tint(color, gamma));
    let step = Real::ONE / Real::from_int(half);
    let mut place = Real::ZERO;
    let mut shades = Vec::new();
    for _ in 0..=half {
        let mixed = |share: Real| paired(first, last, |from, to| from * (Real::ONE - share) + to * share);
        let tint = match &line.blend {
            Blend::One(power) if !power.equals(Real::ONE) && Real::ZERO.below(*power) => mixed(raised(place, *power)),
            Blend::One(_) => mixed(place),
            Blend::Factors(pairs) => mixed(share(pairs, place)),
            Blend::Colors(pairs) => chosen(pairs, place, gamma),
        };
        shades.push(if gamma { dimmed(tint) } else { packed(tint.map(Real::to_int)) });
        place = place + step;
    }
    shades
}

/// 表の場所の色 `from` と次の色 `to` を、`weight` / 256 で混ぜた色。
///
/// # 契約
/// - 後: 成分ごとの、重みつきの和の四捨五入。16 ビットを超える分は落ちる @kani(gdiplus_ramp_steps)
///
/// 篩型で絞らない: 重みはどの値でも
#[flux_rs::spec(fn((Entry, Entry), u8) -> u32)]
fn stepped(([blue, green, red, alpha], [b, g, r, a]): (Entry, Entry), weight: u8) -> u32 {
    let mix = |from: u16, to: u16| {
        let far = u32::from(to).wrapping_mul(u32::from(weight));
        let [_, high, ..] = u32::from(from).wrapping_mul(256u32.wrapping_sub(u32::from(weight))).wrapping_add(far).wrapping_add(128).to_le_bytes();
        high
    };
    u32::from_le_bytes([mix(blue, b), mix(green, g), mix(red, r), mix(alpha, a)])
}

impl Ramp {
    /// 筆 `line` で、長さ 1 が `dots` 画素の面を塗る色。
    ///
    /// # 契約
    /// - 拒む: 画素から表の位置への行列が作れなければ `None`
    /// - 後: 横に折り返す塗り方 (1 と 3) では、一周おきに逆に進む @test(sake::guests gdipgrad::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 筆の欄はゲストの値でどの値でも
    #[flux_rs::spec(fn(&Line, Real) -> Option<Ramp>)]
    pub(super) fn of(line: &Line, dots: Real) -> Option<Ramp> {
        let half = grain(line);
        let shades = shades(line, half);
        let forward = shades.iter().copied().zip(shades.iter().copied().skip(1));
        let steps = if matches!(line.wrap, 1 | 3) {
            forward.clone().chain(forward.rev().map(|(from, to)| (to, from))).collect()
        } else {
            forward.clone().chain(forward).collect()
        };
        let [x, y, width, height] = line.rect;
        let (right, bottom) = (x + width, y + height);
        let reach = Real::from_int(half << 16);
        let (wide, tall) = ((right - x) / reach, (bottom - y) / reach);
        let table = Matrix::of([wide, Real::ZERO, Real::ZERO, tall, right - wide * reach, bottom - tall * reach]);
        let brush = if dots.equals(Real::ONE) { line.matrix } else { line.matrix.scaled(dots, dots, Order::Append) };
        let [across, _, down, _, start, _] = table.multiplied(&brush, Order::Append).inverted()?.elements();
        let start = if PAST_INT.at_most(start) { low32(u64::from(i32::MAX.unsigned_abs())) } else { start.to_int() };
        Some(Ramp { steps, across: across.to_int(), down: down.to_int(), start })
    }

    /// 行 `y` の画素 `columns` の色。
    ///
    /// # 契約
    /// - 後: 画素ごとの、不透明度を掛けた色 @test(sake::guests gdipgrad::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&Self, u32, Range<u32>) -> Vec<u32>)]
    pub(super) fn line(&self, y: u32, columns: Range<u32>) -> Vec<u32> {
        let mask = low32(len64(self.steps.len())).wrapping_sub(1);
        let start = self.start.wrapping_add(y.wrapping_mul(self.down));
        let color = |x: u32| {
            let at = start.wrapping_add(x.wrapping_mul(self.across));
            let [_, weight, ..] = at.to_le_bytes();
            self.steps.get(host_len(at >> 16 & mask)).map_or(0, |step| stepped(*step, weight))
        };
        columns.map(color).collect()
    }
}
