//! 絵の筆の画素の拾い方。

use super::*;

/// 絵の筆の、絵の大きさと並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    /// 絵の大きさ。
    pub size: Size<u32>,
    /// 横の並べ方。
    pub across: Tiling,
    /// 縦の並べ方。
    pub down: Tiling,
}

impl Picture {
    /// 左の列が `corner` の所から並べたとき、列 `at` に写る絵の列。繰り返さない絵の外は `None`。
    #[must_use]
    pub fn column(&self, at: u32, corner: i32) -> Option<u32> {
        self.across.place(i64::from(at).wrapping_sub(i64::from(corner)), self.size.width)
    }

    /// 上の行が `corner` の所から並べたとき、行 `at` に写る絵の行。繰り返さない絵の外は `None`。
    #[must_use]
    pub fn row(&self, at: u32, corner: i32) -> Option<u32> {
        self.down.place(i64::from(at).wrapping_sub(i64::from(corner)), self.size.height)
    }

    /// 絵の中の位置 `spot` の周りの 4 画素を `texel` で読んで混ぜた色。
    ///
    /// # 契約
    /// - 拒む: `texel` の失敗
    /// - 後: 並べない所の画素は 0 として混ぜた色 @test(the_identity_samples_the_tiled_picture) @test(sake::guests gdipwarp::the_default_host_matches_windows)
    pub fn sample<E>(&self, spot: Spot, mut texel: impl FnMut(Point<u32>) -> Result<u32, E>) -> Result<u32, E> {
        let mut four = [0_u32; 4];
        for (color, (right, below)) in four.iter_mut().zip([(0, 0), (1, 0), (0, 1), (1, 1)]) {
            let column = self.across.place(i64::from(spot.column).wrapping_add(right), self.size.width);
            let row = self.down.place(i64::from(spot.row).wrapping_add(below), self.size.height);
            if let (Some(x), Some(y)) = (column, row) {
                *color = texel(Point { x, y })?;
            }
        }
        let [upper_left, upper_right, lower_left, lower_right] = four;
        Ok(Quad { upper: [upper_left, upper_right], lower: [lower_left, lower_right] }.blended(spot))
    }

    /// 描く先の画素 `at` の色を、写し `warp` で拾う。
    ///
    /// # 契約
    /// - 拒む: `texel` の失敗
    /// - 後: [`Warp::spot`] の位置の [`Picture::sample`] @test(the_identity_samples_the_tiled_picture)
    pub fn warped<E>(&self, warp: &Warp, at: Point<u32>, texel: impl FnMut(Point<u32>) -> Result<u32, E>) -> Result<u32, E> {
        self.sample(warp.spot(at), texel)
    }
}

/// 移動を整数とみなす、整数からの距離の上の端 (1/64)。
pub(super) const SNAP: Real = Real::from_bits(0x3c80_0000);

/// 行列 `matrix` が整数の平行移動とみなせるなら、その移動。
///
/// # 契約
/// - 拒む: 回転・拡大・ずらしがあるか、移動が整数から [`SNAP`] より遠いか、大きさが [`FAR`] 以上なら `None`
/// - 後: 横と縦の移動 @test(only_near_whole_shifts_move) @test(sake::guests gdiptile::the_default_host_matches_windows)
#[must_use]
pub fn whole_shift(matrix: &Matrix) -> Option<(i32, i32)> {
    let [m11, m12, m21, m22, dx, dy] = matrix.elements();
    let still = m11.equals(Real::ONE) && m22.equals(Real::ONE) && m12.equals(Real::ZERO) && m21.equals(Real::ZERO);
    let nearest = |value: Real| (value + Real::HALF).floored();
    let whole = |value: Real| value.abs().below(FAR) && !SNAP.below((Real::from_int(nearest(value)) - value).abs());
    if still && whole(dx) && whole(dy) { Some((nearest(dx), nearest(dy))) } else { None }
}

/// 位置 `from` から `count` 個の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    /// 始めの位置。
    pub from: i64,
    /// 数。
    pub count: u64,
}

impl Stretch {
    /// 範囲 `clip` と 0 から `limit` の前までの両方に入る位置。
    ///
    /// # 契約
    /// - 後: 三つの範囲の重なり。無ければ空 @kani(gdiplus_printed_spans) @test(a_stretch_keeps_what_all_three_hold)
    #[must_use]
    pub fn within(self, clip: Option<Range<i64>>, limit: u32) -> Range<u32> {
        let (first, last) = clip.map(|clip| (clip.start, clip.end)).absent(Absent::Omitted, (0, i64::MAX));
        let start = self.from.max(first).max(0);
        let end = self.from.saturating_add_unsigned(self.count).min(last).min(i64::from(limit));
        match (u32::try_from(start), u32::try_from(end)) {
            (Ok(start), Ok(end)) if start < end => start..end,
            _ => 0..0,
        }
    }
}
