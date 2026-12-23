//! JPEG の部品ごとの標本を、画素の行にする。

use super::Colors;

/// 一つの部品の標本。読んだ行より下は 128。
#[derive(Clone, Debug, Default)]
pub(super) struct Plane {
    /// 一行の、区画の端まで入れた標本の数。
    pub(super) stride: usize,
    pub(super) samples: Vec<u8>,
}

/// 部品の、絵に対する細かさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Extent {
    /// 部品の標本の横と縦の数。
    pub(super) width: usize,
    pub(super) height: usize,
    /// 標本一つの、画素の横と縦の数。
    pub(super) across: usize,
    pub(super) down: usize,
    /// 近い標本を混ぜて広げるか。
    pub(super) blend: bool,
}

impl Plane {
    /// 上から `y` 行目の、初めの `width` 個の標本。
    ///
    /// # 契約
    /// - 後: `width` 個の標本。読んでいない行は 128 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 番目はどの値でも
    #[flux_rs::spec(fn(&Self, usize, usize) -> Vec<u8>)]
    fn row(&self, y: usize, width: usize) -> Vec<u8> {
        let mut row = vec![128; width];
        for (to, from) in row.iter_mut().zip(self.samples.iter().skip(y.saturating_mul(self.stride))) {
            *to = *from;
        }
        row
    }

    /// 画素の `y` 行目の、`width` 画素に広げた標本。
    ///
    /// # 契約
    /// - 後: 横か縦に 2 倍の部品は近い標本を 3 対 1 で混ぜ、ほかは標本を繰り返す。幅が 2 以下の横に 2 倍の部品と、`blend` でない部品も繰り返す @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 番目はどの値でも
    #[flux_rs::spec(fn(&Self, Extent, usize, usize) -> Vec<u8>)]
    pub(super) fn spread(&self, extent: Extent, y: usize, width: usize) -> Vec<u8> {
        let Extent { width: held, height, across, down, blend } = extent;
        let last = height.saturating_sub(1);
        let at = y.checked_div(down).unwrap_or(0);
        let below = !y.is_multiple_of(2);
        let near = self.row(at.min(last), held);
        let next = if below { at.saturating_add(1) } else { at.saturating_sub(1) };
        let far = self.row(next.min(last), held);
        let mut out: Vec<u8> = Vec::with_capacity(width.saturating_add(across));
        match (across, down) {
            (1, 1) => out.extend_from_slice(&near),
            (1, 2) if blend => {
                let half = if below { 2 } else { 1 };
                for sum in blended(&near, &far) {
                    out.push(mixed(sum, half, 2));
                }
            }
            (2, 1) if blend && held > 2 => {
                let sums: Vec<u32> = near.iter().copied().map(u32::from).collect();
                doubled(&sums, (2, 1, 2), &mut out);
            }
            (2, 2) if blend && held > 2 => {
                doubled(&blended(&near, &far), (4, 8, 7), &mut out);
            }
            _ => {
                for sample in near {
                    out.resize(out.len().saturating_add(across), sample);
                }
            }
        }
        out.resize(width, 128);
        out
    }
}

/// 近い標本 3 つと遠い標本 1 つの和。
///
/// # 契約
/// - 後: `near` の 3 倍と `far` の和 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 値はどれでも (折り返す)
#[flux_rs::spec(fn(u32, u32) -> u32)]
const fn three_to_one(near: u32, far: u32) -> u32 {
    near.wrapping_mul(3).wrapping_add(far)
}

/// 近い行と遠い行の、標本ごとの 3 対 1 の和。
///
/// # 契約
/// - 後: 短い方の行の長さの [`three_to_one`] @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 標本はどの値でも
#[flux_rs::spec(fn(&[u8], &[u8]) -> Vec<u32>)]
fn blended(near: &[u8], far: &[u8]) -> Vec<u32> {
    let mut sums = Vec::with_capacity(near.len());
    for (&near, &far) in near.iter().zip(far) {
        sums.push(three_to_one(u32::from(near), u32::from(far)));
    }
    sums
}

/// `half` を足して `bits` ビット小さくした標本。
///
/// # 契約
/// - 後: 標本の範囲に収まる値 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 和はどの値でも
#[flux_rs::spec(fn(u32, u32, u32) -> u8)]
fn mixed(sum: u32, half: u32, bits: u32) -> u8 {
    let [low, ..] = sum.wrapping_add(half).wrapping_shr(bits).min(255).to_le_bytes();
    low
}

/// 横に 2 倍にする。`rule` は小さくするビット数と、左寄りと右寄りに足す数。
///
/// # 契約
/// - 後: 標本ごとに、左寄りと右寄りの二つ。端は隣が無いので、そのまま @test(jpegs_match_the_reference)
/// - 変える: out
///
/// 篩型で絞らない: 和はどの値でも
#[flux_rs::spec(fn(&[u32], (u32, u32, u32), &mut Vec<u8>))]
fn doubled(sums: &[u32], (bits, left, right): (u32, u32, u32), out: &mut Vec<u8>) {
    let mut before = sums.first().copied().unwrap_or(0);
    for (at, &now) in sums.iter().enumerate() {
        let after = sums.get(at.wrapping_add(1)).copied().unwrap_or(now);
        out.push(mixed(three_to_one(now, before), left, bits));
        out.push(mixed(three_to_one(now, after), right, bits));
        before = now;
    }
}

/// 部品ごとの一行を、画素の一行にする。
///
/// # 契約
/// - 後: 灰色は 1 バイト、三色は青から 3 バイト、四色は 4 バイトずつ @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: 行はどのバイト列でも (短い方に合わせる)
#[flux_rs::spec(fn(Colors, &[Vec<u8>]) -> Vec<u8>)]
pub(super) fn pixels(colors: Colors, parts: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    match (colors, parts) {
        (Colors::Gray, [gray]) => out.extend_from_slice(gray),
        (Colors::Rgb, [red, green, blue]) => {
            for ((&red, &green), &blue) in red.iter().zip(green).zip(blue) {
                out.extend_from_slice(&[blue, green, red]);
            }
        }
        (Colors::Light, [light, blue, red]) => {
            for ((&light, &blue), &red) in light.iter().zip(blue).zip(red) {
                out.extend(primaries(light, blue, red).iter().rev());
            }
        }
        (Colors::Cmyk, [cyan, magenta, yellow, black]) => {
            for (((&cyan, &magenta), &yellow), &black) in cyan.iter().zip(magenta).zip(yellow).zip(black) {
                out.extend_from_slice(&[!cyan, !magenta, !yellow, !black]);
            }
        }
        (Colors::LightBlack, [light, blue, red, black]) => {
            for (((&light, &blue), &red), &black) in light.iter().zip(blue).zip(red).zip(black) {
                let [red, green, blue] = primaries(light, blue, red);
                out.extend_from_slice(&[red, green, blue, !black]);
            }
        }
        (Colors::Gray | Colors::Rgb | Colors::Light | Colors::Cmyk | Colors::LightBlack, _) => {}
    }
    out
}

/// 明るさと二つの色の差から、赤・緑・青。
///
/// # 契約
/// - 後: 16 ビットの固定小数点で足し、8 ビットに挟んだ三色 @test(jpegs_match_the_reference)
///
/// 篩型で絞らない: バイトはどの値でも
#[flux_rs::spec(fn(u8, u8, u8) -> [u8; 3])]
fn primaries(light: u8, blue: u8, red: u8) -> [u8; 3] {
    let (cb, cr) = (i32::from(blue).wrapping_sub(128), i32::from(red).wrapping_sub(128));
    let shifts = [
        cr.wrapping_mul(91_881),
        cb.wrapping_mul(-22_554).wrapping_sub(cr.wrapping_mul(46_802)),
        cb.wrapping_mul(116_130),
    ];
    shifts.map(|shift| {
        let [low, ..] = i32::from(light).wrapping_add(shift.wrapping_add(0x8000) >> 16).clamp(0, 255).to_le_bytes();
        low
    })
}
