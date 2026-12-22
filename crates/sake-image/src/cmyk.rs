//! CMYK との変換。
//!
//! Windows は、組み込みの色のプロファイル (RSWOP.icm) と sRGB のプロファイルの間の変換を、格子の表を作って補間する。ここでも同じ表を同じ
//! 整数の計算で作る。表の元 (swop.bin) は Windows 実機で測ったプロファイルの値で、komodaru/kikizake の WIC.TO.CMYK・WIC.FROM.CMYK の規則と同じ
//! ものを 16 ビットの値の並びにしてある。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::palette::Pixel;

/// 測った表 (リトルエンディアンの 16 ビットの値)。並びは [`Tables::new`] の順。
const TABLES: &[u8] = include_bytes!("cmyk/swop.bin");
/// XYZ から sRGB への行列 (1023 * 16 倍)。
const TO_RGB: [[i64; 3]; 3] = [[102_598, -52_947, -16_061], [-32_042, 62_731, 1_095], [2_356, -7_496, 46_007]];
/// sRGB から XYZ への行列 (1023 * 16 倍)。
const FROM_RGB: [[i64; 3]; 3] = [[3_569, 3_152, 1_171], [1_821, 5_867, 496], [114, 794, 5_844]];
/// CIE の曲線の表の使える長さ。
const CURVED: u64 = 0x1af;

/// 測った表。
struct Tables<'a> {
    /// CMYK の四成分の入り口の曲線 (256 段ずつ)。
    inks: &'a [[u8; 2]],
    /// CMYK から Lab への 9^4 の格子 (三成分ずつ)。
    to_lab: &'a [[u8; 2]],
    /// 明度から Y への曲線 (432 段)。
    luminance: &'a [[u8; 2]],
    /// 線形の値から sRGB への曲線 (1024 段)。
    encode: &'a [[u8; 2]],
    /// sRGB から線形の値への曲線 (256 段)。
    decode: &'a [[u8; 2]],
    /// Y から明度への曲線 (432 段)。
    lightness: &'a [[u8; 2]],
    /// Lab の三成分の入り口の曲線 (256 段ずつ、格子の位置に縮めてある)。
    labs: &'a [[u8; 2]],
    /// Lab から CMYK への 17^3 の格子 (四成分ずつ)。
    to_ink: &'a [[u8; 2]],
}

/// 表の `at` 番目の値。
///
/// # 契約
/// - 後: 16 ビットの値。表の外は 0 @test(ink_tables_are_whole)
///
/// 篩型で絞らない: 番目はどの値でも (外は 0)
#[flux_rs::spec(fn(&[[u8; _]], u64) -> u64)]
fn word(table: &[[u8; 2]], at: u64) -> u64 {
    usize::try_from(at).ok().and_then(|at| table.get(at)).map_or(0, |&word| u64::from(u16::from_le_bytes(word)))
}

impl Tables<'static> {
    /// 測った表を分ける。
    ///
    /// # 契約
    /// - 後: 並びの順の八つの表で、余りは無い @test(ink_tables_are_whole)
    #[flux_rs::spec(fn() -> Self)]
    fn new() -> Tables<'static> {
        let words = TABLES.as_chunks::<2>().0;
        let (inks, words) = words.split_at_checked(4 * 256).unwrap_or_default();
        let (to_lab, words) = words.split_at_checked(9 * 9 * 9 * 9 * 3).unwrap_or_default();
        let (luminance, words) = words.split_at_checked(432).unwrap_or_default();
        let (encode, words) = words.split_at_checked(1024).unwrap_or_default();
        let (decode, words) = words.split_at_checked(256).unwrap_or_default();
        let (lightness, words) = words.split_at_checked(432).unwrap_or_default();
        let (labs, to_ink) = words.split_at_checked(3 * 256).unwrap_or_default();
        Tables { inks, to_lab, luminance, encode, decode, lightness, labs, to_ink }
    }
}

/// 256 段の曲線 `curve` (値は `at` 番目を返す) の、16 ビットの値 `value` の所。
///
/// # 契約
/// - 後: 隣の段との間を 8 ビットの端数で補った値 @kani(curves_stay_between_their_steps)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(F, u16) -> u64)]
fn curved<F: Fn(u64) -> u64>(curve: F, value: u16) -> u64 {
    let value = u64::from(value);
    let place = value.wrapping_sub(value >> 8);
    let (at, part) = (place >> 8, place & 0xff);
    let next = if at < 255 { curve(at.wrapping_add(1)) } else { 0 };
    curve(at).wrapping_mul(256_u64.wrapping_sub(part)).wrapping_add(next.wrapping_mul(part)) >> 8
}

/// 格子の中の点。
#[derive(Clone, Copy, Debug)]
struct Spot<const D: usize> {
    /// 格子の番目。
    cell: [u64; D],
    /// 次の番目までの端数。
    part: [u64; D],
    /// 端数の 1 に当たる値。
    one: u64,
    /// 番目の上限。
    top: u64,
}

impl<const D: usize> Spot<D> {
    /// 点を囲む単体の頂点の、格子の並びでの番目と重み。
    ///
    /// # 契約
    /// - 前: 端数は `one` 以下
    /// - 後: 端数の大きい成分から一つずつ進めた、成分の数より一つ多い頂点。重みの和は `one` @test(corners_share_one_whole)
    ///
    /// 篩型で絞らない: 点はどれでも (番目は上限で止める)
    #[flux_rs::spec(fn(Self) -> Vec<(u64, u64)>)]
    fn corners(self) -> Vec<(u64, u64)> {
        let mut order: Vec<(u64, usize)> = self.part.into_iter().zip(0..).collect();
        order.sort_by_key(|&(part, _)| std::cmp::Reverse(part));
        let mut cell = self.cell;
        let side = self.top.wrapping_add(1);
        let mut corners = Vec::with_capacity(D.wrapping_add(1));
        let mut above = self.one;
        for (part, axis) in order {
            corners.push((placed(cell, side), above.wrapping_sub(part)));
            if let Some(at) = cell.get_mut(axis) {
                *at = at.wrapping_add(1).min(self.top);
            }
            above = part;
        }
        corners.push((placed(cell, side), above));
        corners
    }
}

/// 一辺 `side` の格子の並びでの番目。
///
/// # 契約
/// - 後: 後の成分ほど速く進む番目 @test(corners_share_one_whole)
///
/// 篩型で絞らない: 番目はどの値でも
#[flux_rs::spec(fn([u64; _], u64) -> u64)]
fn placed<const D: usize>(cell: [u64; D], side: u64) -> u64 {
    cell.into_iter().fold(0, |at, step| at.wrapping_mul(side).wrapping_add(step))
}

/// 0〜65535 をまっすぐ並べた 1024 段の表の値。
///
/// # 契約
/// - 後: 0 段目は 0、1023 段目は 65535、その後は 0 @kani(straight_steps_reach_both_ends)
///
/// 篩型で絞らない: 段はどの値でも
#[flux_rs::spec(fn(u64) -> u64)]
const fn straight(step: u64) -> u64 {
    if step > 1023 { 0 } else { ((step.wrapping_mul(1025).wrapping_add(16) >> 5).wrapping_mul(65535).wrapping_add(0x3fff)) >> 15 }
}

/// [`straight`] と同じ両端を、別の丸めで並べた 1024 段の表の値。
///
/// # 契約
/// - 後: 0 段目は 0、1023 段目は 65535、その後は 0 @kani(straight_steps_reach_both_ends)
///
/// 篩型で絞らない: 段はどの値でも
#[flux_rs::spec(fn(u64) -> u64)]
fn linear(step: u64) -> u64 {
    if step > 1023 { 0 } else { (step.wrapping_mul(0x4_00fc).wrapping_add(0x7ff) >> 12).min(0xffff) }
}

/// 補間の和 (1 が 2^16 の 16 ビットの値) を、1024 段の表 `steps` を通して 16 ビットに戻す。
///
/// # 契約
/// - 後: 和の上の桁を 1023 段に縮めて、間を補った値 @kani(straight_steps_reach_both_ends)
///
/// 篩型で絞らない: 和はどの値でも (下の 32 ビットを使う)
#[flux_rs::spec(fn(u64, F) -> u64)]
fn settled<F: Fn(u64) -> u64>(total: u64, steps: F) -> u64 {
    let total = total & 0xffff_ffff;
    let total = total.wrapping_add(total >> 16) & 0xffff_ffff;
    let total = total.wrapping_sub(total >> 10) >> 6;
    let (at, part) = (total >> 16, total & 0xffff);
    steps(at).wrapping_mul(0x1_0000_u64.wrapping_sub(part)).wrapping_add(steps(at.wrapping_add(1)).wrapping_mul(part)) >> 16
}

/// 曲線の `at` 段と次の段の間の、256 分の `part` の所の値。
///
/// # 契約
/// - 後: `last` 段からは曲線の終わりの値、手前は二つの段の間 @test(inks_match_the_measured_colors)
///
/// 篩型で絞らない: 段はどの値でも (曲線の端で止める)
#[flux_rs::spec(fn(&F, u64, u64, u64) -> u64)]
fn between<F: Fn(u64) -> u64>(curve: &F, at: u64, part: u64, last: u64) -> u64 {
    if at >= last {
        return curve(last);
    }
    curve(at).wrapping_mul(256_u64.wrapping_sub(part)).wrapping_add(curve(at.wrapping_add(1)).wrapping_mul(part)) >> 8
}

/// 三つの値を行列に掛け、入り口と出口の曲線を通す。
///
/// # 契約
/// - 後: 負は 0、上に出た値は曲線の終わりにした 16 ビットの三つの値 @test(inks_match_the_measured_colors)
///
/// 篩型で絞らない: 値はどれでも (曲線の端で止める)
#[flux_rs::spec(fn([u64; _], &[[i64; _]; _], E, L) -> [u64; _])]
fn mixed<E: Fn(u64) -> u64, L: Fn(u64) -> u64>(values: [u64; 3], matrix: &[[i64; 3]; 3], enter: E, leave: L) -> [u64; 3] {
    let values = values.map(|value| {
        let place = value.wrapping_sub(value >> 8);
        let (at, part) = (place >> 8, place & 0xff);
        (between(&enter, at, part, 255).wrapping_add(2) >> 2).cast_signed()
    });
    matrix.map(|row| {
        let mut total = 0x1ff_i64;
        for (scale, value) in row.into_iter().zip(values) {
            total = total.wrapping_add(scale.wrapping_mul(value));
        }
        let total = (total >> 10).max(0).cast_unsigned();
        let (at, part) = (total >> 8, total & 0xff);
        between(&leave, at, part, 1023) & 0xffff
    })
}

/// Lab の値 (明度は 0〜65535、a と b は 0x8000 が 0) を、1.15 の固定小数点の XYZ にする。
///
/// # 契約
/// - 後: 65535 で止めた三つの値 @test(inks_match_the_measured_colors)
///
/// 篩型で絞らない: 値はどれでも (曲線の外は端の値)
#[flux_rs::spec(fn(&Tables, [u64; _]) -> [u64; _])]
fn xyz_of_lab(tables: &Tables<'_>, lab: [u64; 3]) -> [u64; 3] {
    let look = |place: i64| {
        let Ok(place) = u64::try_from(place) else { return 0 };
        let at = place >> 8;
        if at >= CURVED {
            return 0x1_fffe;
        }
        let (low, high) = (word(tables.luminance, at), word(tables.luminance, at.wrapping_add(1)));
        low.wrapping_mul(2).wrapping_add(high.saturating_sub(low).wrapping_mul(place & 0xff).wrapping_add(0x3f) >> 7)
    };
    let [light, a, b] = lab.map(u64::cast_signed);
    let across = look(light.wrapping_sub(0x4c00).wrapping_add(a.wrapping_mul(19).wrapping_add(15) >> 5));
    let deep = look(light.wrapping_sub(b.wrapping_mul(0x5f).wrapping_add(0x1f) >> 6).wrapping_add(0xbe00));
    [
        (across.wrapping_mul(0x7b6b).wrapping_add(0x4000) >> 15).min(0xffff),
        look(light),
        (deep.wrapping_mul(0x34cb).wrapping_add(0x2000) >> 14).min(0xffff),
    ]
}

/// 1.15 の固定小数点の XYZ を Lab の値にする。
///
/// # 契約
/// - 後: 0 から 65535 の三つの値 @test(inks_match_the_measured_colors)
///
/// 篩型で絞らない: 値はどれでも (曲線の外は端の値)
#[flux_rs::spec(fn(&Tables, [u64; _]) -> [u64; _])]
fn lab_of_xyz(tables: &Tables<'_>, [x, y, z]: [u64; 3]) -> [u64; 3] {
    let look = |place: u64, shift: u32| {
        let at = place.wrapping_shr(shift);
        if at >= CURVED {
            return 0x9c27_i64;
        }
        let one = 1_u64.wrapping_shl(shift);
        let (low, high) = (word(tables.lightness, at), word(tables.lightness, at.wrapping_add(1)));
        let part = place & one.wrapping_sub(1);
        let half = (one >> 1).wrapping_sub(1);
        low.wrapping_add(high.saturating_sub(low).wrapping_mul(part).wrapping_add(half).wrapping_shr(shift)).cast_signed()
    };
    let light = look(y, 7);
    let across = look(x.wrapping_mul(0x213) >> 4, 12);
    let deep = look(z.wrapping_mul(0x26cb) >> 8, 12);
    [
        light.wrapping_mul(2).min(0xffff),
        (across.wrapping_sub(light).wrapping_mul(0x1af).wrapping_add(0x40_0040) >> 7).clamp(0, 0xffff),
        (light.wrapping_sub(deep).wrapping_mul(0x2b1b).wrapping_add(0x1000_1000) >> 13).clamp(0, 0xffff),
    ]
    .map(i64::cast_unsigned)
}

/// 測った格子の、縮めた位置の所の値。
///
/// # 契約
/// - 後: 成分ごとの 16 ビットの値 @test(inks_match_the_measured_colors)
///
/// 篩型で絞らない: 位置はどれでも (格子の端で止める)
#[flux_rs::spec(fn(&[[u8; _]], u64, [u64; _], F) -> [u64; _])]
fn gridded<const D: usize, const N: usize, F: Fn(u64) -> u64>(grid: &[[u8; 2]], side: u64, places: [u64; D], steps: F) -> [u64; N] {
    let places = places.map(|place| place.wrapping_mul(side));
    let spot = Spot { cell: places.map(|place| place >> 16), part: places.map(|place| place & 0xffff), one: 0x1_0000, top: side.wrapping_sub(1) };
    let mut totals = [0_u64; N];
    for (at, weight) in spot.corners() {
        for (total, step) in totals.iter_mut().zip(0_u64..) {
            let value = word(grid, at.wrapping_mul(u64::from(lane(N))).wrapping_add(step));
            *total = total.wrapping_add(weight.wrapping_mul(value));
        }
    }
    totals.map(|total| settled(total, &steps))
}

/// 成分の数を 64 ビットへ広げられる幅にする。
///
/// # 契約
/// - 後: 255 までの数はそのまま @kani(straight_steps_reach_both_ends)
///
/// 篩型で絞らない: 数はどの値でも (下の 8 ビット)
#[flux_rs::spec(fn(usize) -> u8)]
const fn lane(count: usize) -> u8 {
    let [low, ..] = count.to_le_bytes();
    low
}

/// 作った表の補間: 頂点の値を重みで足す。
///
/// # 契約
/// - 後: 成分ごとの和 @test(inks_match_the_measured_colors)
///
/// 篩型で絞らない: 点はどれでも
#[flux_rs::spec(fn(&[[u16; _]], Spot<_>) -> [u64; _])]
fn cubed<const D: usize, const N: usize>(cube: &[[u16; N]], spot: Spot<D>) -> [u64; N] {
    let mut totals = [0_u64; N];
    for (at, weight) in spot.corners() {
        let Some(node) = usize::try_from(at).ok().and_then(|at| cube.get(at)) else { continue };
        for (total, &value) in totals.iter_mut().zip(node) {
            *total = total.wrapping_add(weight.wrapping_mul(u64::from(value)));
        }
    }
    totals
}

/// 64 ビットの値の下の 16 ビット。
///
/// # 契約
/// - 後: 下の 16 ビット @kani(straight_steps_reach_both_ends)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(u64) -> u16)]
const fn low(value: u64) -> u16 {
    let [a, b, ..] = value.to_le_bytes();
    u16::from_le_bytes([a, b])
}

/// CMYK から色への変換。
#[derive(Clone, Debug)]
pub(crate) struct Inks {
    /// 四成分の入り口の曲線 (256 段ずつ)。
    curves: Vec<u16>,
    /// 16^4 の格子の、赤・緑・青。
    cube: Vec<[u16; 3]>,
}

impl Inks {
    /// 表を作る。
    ///
    /// # 契約
    /// - 後: 四成分の曲線と 16^4 の格子の色 @test(inks_match_the_measured_colors)
    #[flux_rs::spec(fn() -> Self)]
    pub(crate) fn new() -> Inks {
        let tables = Tables::new();
        // 格子の位置の曲線はまっすぐ (9 段に縮めてある)。
        let enter = |at: u64| (at.wrapping_mul(257).wrapping_mul(0x1_0000) / 0xffff).wrapping_mul(8) / 9;
        let mut cube = Vec::with_capacity(1 << 16);
        for node in 0..=u16::MAX {
            let node = [node >> 12, node >> 8 & 15, node >> 4 & 15, node & 15].map(|step| curved(enter, step.wrapping_mul(4369)));
            let xyz = xyz_of_lab(&tables, gridded(tables.to_lab, 9, node, straight));
            cube.push(mixed(xyz, &TO_RGB, |at| at.wrapping_mul(257), |at| word(tables.encode, at)).map(low));
        }
        let mut curves = Vec::with_capacity(tables.inks.len());
        for &value in tables.inks {
            curves.push(u16::from_le_bytes(value));
        }
        Inks { curves, cube }
    }

    /// CMYK の画素の、青・緑・赤・透明度。
    ///
    /// # 契約
    /// - 後: 16 ビットで求めて 257 で割って切り捨てた三色と、255 の透明度 @test(inks_match_the_measured_colors)
    ///
    /// 篩型で絞らない: 全ての画素を受ける
    #[flux_rs::spec(fn(&Self, [u8; _]) -> [u8; _])]
    pub(crate) fn pixel(&self, inks: Pixel) -> Pixel {
        let mut places = [0; 4];
        for ((place, ink), curve) in places.iter_mut().zip(inks).zip(self.curves.as_chunks::<256>().0) {
            let bent = curved(|at| usize::try_from(at).ok().and_then(|at| curve.get(at)).copied().map_or(0, u64::from), u16::from_le_bytes([ink, ink]));
            *place = (bent.wrapping_mul(0x1_0000) / 0xffff).wrapping_mul(15) / 16;
        }
        let spot = Spot { cell: places.map(|place| place >> 12), part: places.map(|place| place & 0xfff), one: 0x1000, top: 15 };
        let [red, green, blue] = cubed(&self.cube, spot).map(|total| eighth(settled(total.wrapping_mul(16), linear)));
        [blue, green, red, u8::MAX]
    }
}

/// 16 ビットの値の上の 8 ビット (257 で割って切り捨てた値)。
///
/// # 契約
/// - 後: 65535 なら 255 @kani(straight_steps_reach_both_ends)
///
/// 篩型で絞らない: 値はどれでも (下の 16 ビット)
#[flux_rs::spec(fn(u64) -> u8)]
const fn eighth(value: u64) -> u8 {
    let [byte, _] = (low(value) / 257).to_le_bytes();
    byte
}

/// 色から CMYK への変換。
#[derive(Clone, Debug)]
pub(crate) struct Inking {
    /// 32^3 の格子の、C・M・Y・K。
    cube: Vec<[u16; 4]>,
}

impl Inking {
    /// 表を作る。
    ///
    /// # 契約
    /// - 後: 32^3 の格子の CMYK @test(inks_match_the_measured_colors)
    #[flux_rs::spec(fn() -> Self)]
    pub(crate) fn new() -> Inking {
        let tables = Tables::new();
        let step = |value: u64| value << 11 | value << 6 | value << 1 | value >> 4;
        let mut cube = Vec::with_capacity(1 << 15);
        for node in 0..1_u64 << 15 {
            let rgb = [step(node >> 10), step(node >> 5 & 31), step(node & 31)];
            let lab = lab_of_xyz(&tables, mixed(rgb, &FROM_RGB, |at| word(tables.decode, at), linear));
            let mut places = [0; 3];
            for ((place, value), start) in places.iter_mut().zip(lab).zip([0_u64, 256, 512]) {
                *place = curved(|at| word(tables.labs, start.wrapping_add(at)), low(value));
            }
            cube.push(gridded(tables.to_ink, 17, places, linear).map(low));
        }
        Inking { cube }
    }

    /// 画素の C・M・Y・K。透明度は見ない。
    ///
    /// # 契約
    /// - 後: 16 ビットで求めて 257 で割って切り捨てた四つの値 @test(inks_match_the_measured_colors)
    ///
    /// 篩型で絞らない: 全ての画素を受ける
    #[flux_rs::spec(fn(&Self, [u8; _]) -> [u8; _])]
    pub(crate) fn pixel(&self, [blue, green, red, _]: Pixel) -> Pixel {
        let enter = |at: u64| (at.wrapping_mul(257).wrapping_mul(0x1_0000) / 0xffff).wrapping_mul(31) / 32;
        let places = [red, green, blue].map(|value| curved(enter, u16::from_le_bytes([value, value])));
        let spot = Spot { cell: places.map(|place| place >> 11), part: places.map(|place| place & 0x7ff), one: 0x800, top: 31 };
        cubed(&self.cube, spot).map(|total| {
            let total = total.wrapping_add(total >> 16);
            let total = total.wrapping_sub(total >> 10);
            let (at, part) = (total >> 17, total >> 8 & 0x1ff);
            let shown = straight(at).wrapping_mul(512_u64.wrapping_sub(part)).wrapping_add(straight(at.wrapping_add(1)).wrapping_mul(part)) >> 9;
            eighth(shown)
        })
    }
}
