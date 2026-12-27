//! 一つの面の画素と、動き補償の写し。

use sake_save::Save;
use crate::Broken;
use crate::motion::Halves;

/// 一つの面 (輝度か色差)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Plane {
    /// 一行のバイト数 (マクロブロックの数の倍数)。
    #[save(1)]
    pub(super) stride: usize,
    /// 上の行から。
    #[save(2)]
    pub(super) pixels: Vec<u8>,
}

/// 半画素の位置の画素の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Between {
    Whole,
    Across,
    Down,
    Both,
}

/// 二つの画素の平均 (0.5 は切り上げ)。
///
/// # 契約
/// - 後: (a+b+1)/2 の切り捨て @kani(averages_round_half_up)
pub(super) const fn average(a: u8, b: u8) -> u8 {
    a.midpoint(b).wrapping_add((a ^ b) & 1)
}

/// 四つの画素の平均 (0.5 は切り上げ)。
///
/// # 契約
/// - 後: (a+b+c+d+2)/4 の切り捨て @kani(averages_round_half_up)
pub(super) fn average_of_four(a: u8, b: u8, c: u8, d: u8) -> u8 {
    let sum = u16::from(a).wrapping_add(u16::from(b)).wrapping_add(u16::from(c)).wrapping_add(u16::from(d)).wrapping_add(2);
    let [low, _] = (sum / 4).to_le_bytes();
    low
}

impl Plane {
    /// 全てが `value` の面。
    ///
    /// # 契約
    /// - 後: 一行 `stride` バイトで `rows` 行の面 @test(a_stream_decodes_to_the_measured_pictures)
    pub(super) fn filled(stride: usize, rows: usize, value: u8) -> Plane {
        Plane { stride, pixels: vec![value; stride.saturating_mul(rows)] }
    }

    /// `top` 行目の、`left` 列目から右の画素。
    ///
    /// # 契約
    /// - 拒む: 面の外なら `None`
    /// - 後: その行の右端までの画素 @test(a_stream_decodes_to_the_measured_pictures)
    pub(super) fn row(&self, left: usize, top: usize) -> Option<&[u8]> {
        let start = top.checked_mul(self.stride)?;
        self.pixels.get(start..start.checked_add(self.stride)?)?.get(left..)
    }

    /// `top` 行目の、`left` 列目から右の `SIDE` 個の画素を書き換えるために貸す。
    ///
    /// # 契約
    /// - 拒む: 面の外なら `None`
    /// - 後: その行の `SIDE` 個の画素 @test(a_stream_decodes_to_the_measured_pictures)
    #[flux_rs::spec(fn(&mut Self, usize, usize) -> Option<&mut [u8; _]>)]
    pub(super) fn row_mut<const SIDE: usize>(&mut self, left: usize, top: usize) -> Option<&mut [u8; SIDE]> {
        let start = top.checked_mul(self.stride)?;
        self.pixels.get_mut(start..start.checked_add(self.stride)?)?.get_mut(left..)?.first_chunk_mut::<SIDE>()
    }

    /// 一辺 `SIDE` のブロックを、`source` の `halves` だけ動いた所から写す。`mix` なら今の画素と平均する。
    ///
    /// # 契約
    /// - 拒む: 動いた先が面の外なら [`Broken::Order`]
    /// - 後: 半画素の位置は隣の画素との平均 @test(a_stream_decodes_to_the_measured_pictures)
    /// - 失敗: 変えうる self — 読めた所まで進む
    #[flux_rs::spec(fn(&mut Self, (usize, usize), &Plane, Halves, bool) -> Result<(), Broken>)]
    pub(super) fn copy<const SIDE: usize>(&mut self, (left, top): (usize, usize), source: &Plane, halves: Halves, mix: bool) -> Result<(), Broken> {
        let place = |at: usize, halves: i16| at.checked_add_signed(isize::from(halves >> 1)).ok_or(Broken::Order);
        let (from_left, from_top) = (place(left, halves.right)?, place(top, halves.down)?);
        let between = match (halves.right & 1, halves.down & 1) {
            (0, 0) => Between::Whole,
            (_, 0) => Between::Across,
            (0, _) => Between::Down,
            (..) => Between::Both,
        };
        for down in 0..SIDE {
            let from = from_top.saturating_add(down);
            let row = source.row(from_left, from).ok_or(Broken::Order)?;
            let mut line = *row.first_chunk::<SIDE>().ok_or(Broken::Order)?;
            let across = || row.get(1..).and_then(<[u8]>::first_chunk::<SIDE>).ok_or(Broken::Order);
            let below = source.row(from_left, from.saturating_add(1));
            match between {
                Between::Whole => {}
                Between::Across => line.iter_mut().zip(across()?).for_each(|(a, b)| *a = average(*a, *b)),
                Between::Down => {
                    let below = below.and_then(<[u8]>::first_chunk::<SIDE>).ok_or(Broken::Order)?;
                    line.iter_mut().zip(below).for_each(|(a, b)| *a = average(*a, *b));
                }
                Between::Both => {
                    let below = below.ok_or(Broken::Order)?;
                    let below_left = below.first_chunk::<SIDE>().ok_or(Broken::Order)?;
                    let below_right = below.get(1..).and_then(<[u8]>::first_chunk::<SIDE>).ok_or(Broken::Order)?;
                    let others = across()?.iter().zip(below_left.iter().zip(below_right));
                    line.iter_mut().zip(others).for_each(|(a, (b, (c, d)))| *a = average_of_four(*a, *b, *c, *d));
                }
            }
            let to = self.row_mut::<SIDE>(left, top.saturating_add(down)).ok_or(Broken::Order)?;
            if mix {
                to.iter_mut().zip(&line).for_each(|(to, from)| *to = average(*to, *from));
            } else {
                *to = line;
            }
        }
        Ok(())
    }

    /// 8x8 のブロックを置く。`add` なら今の画素に足す。
    ///
    /// # 契約
    /// - 拒む: 面の外なら [`Broken::Order`]
    /// - 後: 0〜255 に切り詰めた画素 @test(a_stream_decodes_to_the_measured_pictures)
    /// - 失敗: 変えうる self — 読めた所まで進む
    #[flux_rs::spec(fn(&mut Self, (usize, usize), &[[i16; _]; _], bool) -> Result<(), Broken>)]
    pub(super) fn put(&mut self, (left, top): (usize, usize), pixels: &[[i16; 8]; 8], add: bool) -> Result<(), Broken> {
        for (down, pixels) in pixels.iter().enumerate() {
            let row = self.row_mut::<8>(left, top.saturating_add(down)).ok_or(Broken::Order)?;
            for (to, pixel) in row.iter_mut().zip(pixels) {
                let base = if add { i16::from(*to) } else { 0 };
                let [low, _] = base.wrapping_add(*pixel).clamp(0, 255).to_le_bytes();
                *to = low;
            }
        }
        Ok(())
    }
}
