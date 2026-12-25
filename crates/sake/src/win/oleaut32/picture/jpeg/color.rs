//! 色差の滑らかな拡大 (jdsample.c の fancy) と YCbCr から B G R (jdcolor.c)。

use super::Refusal::{self, Invariant};
use super::up;

/// 標本化の形 (Y の倍率と色差の倍率)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sampling {
    /// 一つの成分 (灰色)。
    Gray,
    /// 4:4:4。
    Full,
    /// 4:2:2 (横に 2 倍)。
    H2V1,
    /// 4:2:0 (縦横に 2 倍)。
    H2V2,
}

/// 一つの成分の標本の平面。
#[derive(Clone, Debug)]
pub(super) struct Plane {
    /// 平面の幅 (区画の数の 8 倍)。
    pub(super) width: usize,
    /// 標本 (行の順)。
    pub(super) samples: Vec<u8>,
}

impl Plane {
    /// (x, y) の標本。平面の外は 0。
    ///
    /// # 契約
    /// - 後: 平面の中ならその標本、外なら 0 @test(sake::guests olepicture::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, usize, usize) -> i32)]
    pub(super) fn at(&self, x: usize, y: usize) -> i32 {
        if x >= self.width {
            return 0;
        }
        self.samples.get(y.wrapping_mul(self.width).wrapping_add(x)).map_or(0, |sample| i32::from(*sample))
    }
}

/// 色差の平面を滑らかに拡大した、出力の行 `y` の標本 (幅 `w`)。
///
/// # 契約
/// - 前: `cw` (縮めた幅) は 3 以上
/// - 後: 4:4:4 はそのまま、4:2:2 は h2v1、4:2:0 は h2v2 の滑らかな拡大 (上下の端の外の行は端の行) の標本の行 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Plane, Sampling, usize, usize, usize, usize) -> Vec<i32>)]
fn chroma_row(plane: &Plane, shape: Sampling, y: usize, w: usize, cw: usize, ch: usize) -> Vec<i32> {
    match shape {
        Sampling::Gray | Sampling::Full => (0..w).map(|x| plane.at(x, y)).collect(),
        Sampling::H2V1 => {
            let mut row = Vec::with_capacity(cw.wrapping_mul(2));
            for x in 0..cw {
                let this = plane.at(x, y).wrapping_mul(3);
                let left = if x == 0 { None } else { Some(plane.at(x.wrapping_sub(1), y)) };
                let right = if x.wrapping_add(1) == cw { None } else { Some(plane.at(x.wrapping_add(1), y)) };
                row.push(left.map_or(this / 3, |left| this.wrapping_add(left).wrapping_add(1).wrapping_shr(2)));
                row.push(right.map_or(this / 3, |right| this.wrapping_add(right).wrapping_add(2).wrapping_shr(2)));
            }
            row.truncate(w);
            row
        }
        Sampling::H2V2 => {
            let source = y / 2;
            let other = if y.is_multiple_of(2) { source.saturating_sub(1) } else { source.wrapping_add(1).min(ch.wrapping_sub(1)) };
            let sum = |x: usize| plane.at(x, source).wrapping_mul(3).wrapping_add(plane.at(x, other));
            let mut row = Vec::with_capacity(cw.wrapping_mul(2));
            for x in 0..cw {
                let this = sum(x);
                let left = if x == 0 { this.wrapping_mul(4).wrapping_add(8).wrapping_shr(4) } else { this.wrapping_mul(3).wrapping_add(sum(x.wrapping_sub(1))).wrapping_add(8).wrapping_shr(4) };
                let right = if x.wrapping_add(1) == cw { this.wrapping_mul(4).wrapping_add(7).wrapping_shr(4) } else { this.wrapping_mul(3).wrapping_add(sum(x.wrapping_add(1))).wrapping_add(7).wrapping_shr(4) };
                row.push(left);
                row.push(right);
            }
            row.truncate(w);
            row
        }
    }
}

/// YCbCr から RGB の固定小数点の定数 (SCALEBITS 16)。
const FIX_1_40200: i32 = 91881;
const FIX_1_77200: i32 = 116_130;
const FIX_0_71414: i32 = 46802;
const FIX_0_34414: i32 = 22554;
/// 0.5 (SCALEBITS 16)。
const ONE_HALF: i32 = 32768;

/// 0..=255 に切り詰める (jdmaster.c の sample_range_limit)。
///
/// # 契約
/// - 後: 0 未満は 0、255 を超えれば 255、他はそのまま @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i32) -> u8)]
fn clamp(value: i32) -> u8 {
    u8::try_from(value.clamp(0, 255)).unwrap_or(u8::MAX)
}

/// 平面を B G R の画素にする。
///
/// # 契約
/// - 前: `planes` は形 `shape` の成分の平面
/// - 拒む: 平面の数が形と合わなければ理由
/// - 後: 上から下の `w` x `h` の B G R (灰色は三つとも Y、色は jdcolor.c の ycc_rgb_convert の表) @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[Plane], Sampling, usize, usize) -> Result<Vec<u8>, Refusal>)]
pub(super) fn colors(planes: &[Plane], shape: Sampling, w: usize, h: usize) -> Result<Vec<u8>, Refusal> {
    let mut bgr = Vec::with_capacity(w.wrapping_mul(h).wrapping_mul(3));
    match (shape, planes) {
        (Sampling::Gray, [gray]) => {
            for y in 0..h {
                for x in 0..w {
                    let value = clamp(gray.at(x, y));
                    bgr.extend_from_slice(&[value, value, value]);
                }
            }
        }
        (Sampling::Full | Sampling::H2V1 | Sampling::H2V2, [luma, cb, cr]) => {
            let (hdiv, vdiv) = match shape {
                Sampling::Gray | Sampling::Full => (1, 1),
                Sampling::H2V1 => (2, 1),
                Sampling::H2V2 => (2, 2),
            };
            let (cw, ch) = (up(w, hdiv), up(h, vdiv));
            for y in 0..h {
                let blue = chroma_row(cb, shape, y, w, cw, ch);
                let red = chroma_row(cr, shape, y, w, cw, ch);
                for (x, (cb, cr)) in blue.iter().zip(red.iter()).enumerate() {
                    let luma = luma.at(x, y);
                    let (cb, cr) = (cb.wrapping_sub(128), cr.wrapping_sub(128));
                    let r = luma.wrapping_add(FIX_1_40200.wrapping_mul(cr).wrapping_add(ONE_HALF).wrapping_shr(16));
                    let g = luma.wrapping_add(FIX_0_34414.wrapping_neg().wrapping_mul(cb).wrapping_add(ONE_HALF).wrapping_add(FIX_0_71414.wrapping_neg().wrapping_mul(cr)).wrapping_shr(16));
                    let b = luma.wrapping_add(FIX_1_77200.wrapping_mul(cb).wrapping_add(ONE_HALF).wrapping_shr(16));
                    bgr.extend_from_slice(&[clamp(b), clamp(g), clamp(r)]);
                }
            }
        }
        (Sampling::Gray | Sampling::Full | Sampling::H2V1 | Sampling::H2V2, _) => return Err(Invariant("形と合わない成分の数")),
    }
    Ok(bgr)
}
