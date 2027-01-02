//! 描く面: 色・アルファ・奥行き・ステンシル・累積 (kikizake の opengl、Windows 実機)。
//!
//! 行は GL の順 (0 が一番下)。色は DIB の画素の値のまま持つので、ウィンドウやビットマップの行をそのまま出し入れできる。

use sake_geom::Point;
use sake_geom::Size;
pub mod accum;
pub mod blend;
pub mod blit;
pub mod cells;
pub mod clear;
pub mod copy;
pub mod draw;
pub mod pen;
pub mod read;
pub mod thick;

mod present;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::format::{Buffers, Color, Depth, Format, Kind, STENCIL_BITS};
use crate::frame::cells::{Cells, Channels};
use crate::names::{Side, StencilOp};
use crate::number::{index, narrow, wide, word};
use crate::query::Look;
use crate::state::{Area, StencilBuffer};

mod access;

mod bounds;
mod depth;
mod offscreen;

pub use bounds::{Bounds, Plane};
pub use present::Strip;
pub use depth::{indexed, planes, read_plane};
pub(crate) use offscreen::{Images, OFFSCREEN};
pub(crate) use depth::{cleared_depth, depth_value, fixed_depth, stored_depth};

/// 面の全ての値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Frame {
    /// 形式。
    format: Format,
    /// 画素の値の置き方。
    cells: Cells,
    /// 幅。
    width: u32,
    /// 高さ。
    height: u32,
    /// 見えている面の画素。
    front: Vec<u32>,
    /// 裏の面の画素 (一枚の形式なら空)。
    back: Vec<u32>,
    /// アルファ (無い形式なら空)。
    alpha: Vec<u8>,
    /// 奥行き。32 ビットの面では 2 の 32 乗 (窓の奥行き 1.0) も持つ。
    depth: Vec<u64>,
    /// ステンシル。
    stencil: Vec<u8>,
    /// 累積 (無い形式なら空)。
    accum: Vec<[i16; 4]>,
    /// 複数の標本の面の一枚なら、その標本の画素の中心からの位置 (1/16 画素)。
    sample: Option<[i8; 2]>,
}

impl Frame {
    /// 全ての値が 0 の面。
    ///
    /// # 契約
    /// - 後: 形式にある面だけがあり、全ての値は 0 @test(rows_go_in_and_out)
    #[must_use]
    pub fn new(format: Format, Size { width, height }: Size<u32>) -> Frame {
        let size = index(width).saturating_mul(index(height));
        let only = |on: bool| if on { size } else { 0 };
        let (accum, _) = format.accum();
        Frame {
            format,
            cells: Cells::new(format, false, &[]),
            width,
            height,
            front: vec![0; size],
            back: vec![0; only(format.buffers == Buffers::Double)],
            alpha: vec![0; only(format.alpha_bits() > 0)],
            depth: vec![0; size],
            stencil: vec![0; size],
            accum: vec![[0; 4]; only(accum > 0)],
            sample: None,
        }
    }

    /// 描く先の画素の置き方を `cells` にする。
    ///
    /// # 契約
    /// - 後: この後に読み書きする画素の値が `cells` の置き方になる。持っている値は変えない @test(rows_go_in_and_out)
    pub fn dress(&mut self, cells: Cells) {
        self.cells = cells;
    }

    /// 大きさを変える。
    ///
    /// # 契約
    /// - 後: 左上の揃う所の値は残り、増えた所は 0 @test(resizing_keeps_the_top_left)
    #[flux_rs::spec(fn(&mut Self, Size<u32>))]
    pub fn resize(&mut self, Size { width, height }: Size<u32>) {
        let (from, to) = (self.size(), Size { width, height });
        moved(&mut self.front, from, to);
        moved(&mut self.back, from, to);
        moved(&mut self.alpha, from, to);
        moved(&mut self.depth, from, to);
        moved(&mut self.stencil, from, to);
        moved(&mut self.accum, from, to);
        Size { width: self.width, height: self.height } = to;
    }

    /// 色の成分の置き方。
    ///
    /// # 契約
    /// - 後: 描く先の画素のもの @test(rows_go_in_and_out)
    #[must_use]
    pub const fn channels(&self) -> Channels {
        self.cells.channels()
    }

    /// 形式。
    ///
    /// # 契約
    /// - 後: 作ったときの形式 @test(rows_go_in_and_out)
    #[must_use]
    pub const fn format(&self) -> Format {
        self.format
    }

    /// 幅と高さ。
    ///
    /// # 契約
    /// - 後: 作ったときの幅と高さ @test(rows_go_in_and_out)
    #[must_use]
    pub const fn size(&self) -> Size<u32> {
        Size { width: self.width, height: self.height }
    }

    /// 複数の標本の面の一枚なら、その標本の位置。
    ///
    /// # 契約
    /// - 後: 置いた値 @test(rows_go_in_and_out)
    #[must_use]
    pub(crate) const fn sample(&self) -> Option<[i8; 2]> {
        self.sample
    }

    /// 状態の答えに出る、この面の様子。
    ///
    /// # 契約
    /// - 後: 高さと、描く先の画素の赤・緑・青のビット数 @test(rows_go_in_and_out)
    #[must_use]
    pub const fn look(&self) -> Look {
        Look { height: self.height, bits: self.channels().bits() }
    }

    /// 下から `y` 番目の行の、面の上からの番号。
    ///
    /// # 契約
    /// - 後: 一番上の行が 0。面より上の行も 0 @test(rows_go_in_and_out)
    #[must_use]
    pub(crate) const fn down(&self, y: u32) -> u32 {
        self.height.saturating_sub(y).saturating_sub(1)
    }

    /// 全ての画素の範囲。
    ///
    /// # 契約
    /// - 後: 0 から幅と高さまで @test(bounds_stay_inside_the_frame)
    #[must_use]
    pub const fn bounds(&self) -> Bounds {
        Bounds { left: 0, right: self.width, bottom: 0, top: self.height }
    }

    /// 画素 (x, y) の番号。
    ///
    /// # 契約
    /// - 拒む: 面の外は `None`
    /// - 後: 下の行から数えた番号 @test(rows_go_in_and_out)
    const fn spot(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        Some(index(y).saturating_mul(index(self.width)).saturating_add(index(x)))
    }

    /// 行 `y` の列 `left` から `right` の前までの画素の番号。
    ///
    /// # 契約
    /// - 拒む: 面の外にかかれば空
    /// - 後: 続いた番号 @test(rows_go_in_and_out)
    fn row(&self, y: u32, left: u32, right: u32) -> core::ops::Range<usize> {
        let first = self.spot(left, y).filter(|_| left < right && right <= self.width);
        first.map(|first| first..first.saturating_add(index(right.saturating_sub(left)))).absent(Absent::NotFound, 0..0)
    }

    /// 色の面 `plane` の画素。
    ///
    /// # 契約
    /// - 後: 下の行から並べた画素の値。一枚の形式の裏の面は空 @test(rows_go_in_and_out)
    #[must_use]
    pub fn pixels(&self, plane: Plane) -> &[u32] {
        match plane {
            Plane::Front => &self.front,
            Plane::Back => &self.back,
        }
    }

    /// 色の面 `plane` の画素を書き換える切れ端。
    ///
    /// # 契約
    /// - 後: [`Frame::pixels`] と同じ画素 @test(rows_go_in_and_out)
    #[flux_rs::spec(fn(&mut Self, Plane) -> &mut [u32])]
    pub fn pixels_mut(&mut self, plane: Plane) -> &mut [u32] {
        match plane {
            Plane::Front => &mut self.front,
            Plane::Back => &mut self.back,
        }
    }

    /// 色の面 `plane` の、行 `y` の全ての画素。
    ///
    /// # 契約
    /// - 拒む: 面の無い行は空
    /// - 後: 左からの画素の値 @test(rows_go_in_and_out)
    #[must_use]
    pub fn line(&self, plane: Plane, y: u32) -> &[u32] {
        self.pixels(plane).get(self.row(y, 0, self.width)).absent(Absent::PastEnd, &[])
    }

    /// 色の面 `plane` の、行 `y` の全ての画素を書き換える切れ端。
    ///
    /// # 契約
    /// - 拒む: 面の無い行は空
    /// - 後: [`Frame::line`] と同じ画素 @test(rows_go_in_and_out)
    #[flux_rs::spec(fn(&mut Self, Plane, u32) -> &mut [u32])]
    pub fn line_mut(&mut self, plane: Plane, y: u32) -> &mut [u32] {
        let row = self.row(y, 0, self.width);
        self.pixels_mut(plane).get_mut(row).absent(Absent::PastEnd, &mut [])
    }
}

/// 大きさ `from` (幅と高さ) の面の値 `values` を、大きさ `to` に置き直す。面が無ければ (空なら) 何もしない。
///
/// # 契約
/// - 後: 左上の揃う所の値は残り、増えた所は初めの値 @test(resizing_keeps_the_top_left)
#[flux_rs::spec(fn<T>(&mut Vec<T>, Size<u32>, Size<u32>))]
fn moved<T: Copy + Default>(values: &mut Vec<T>, Size { width, height }: Size<u32>, Size { width: wide, height: high }: Size<u32>) {
    if values.is_empty() {
        return;
    }
    let mut made = Vec::new();
    for y in 0..high {
        // 上の行から数えて同じ行。
        let held = (y.saturating_add(height)).checked_sub(high).map(|y| {
            let first = index(y).saturating_mul(index(width));
            values.get(first..first.saturating_add(index(width))).absent(Absent::PastEnd, &[])
        }).absent(Absent::PastEnd, &[][..]);
        for x in 0..index(wide) {
            made.push(held.get(x).copied().absent_default(Absent::PastEnd));
        }
    }
    *values = made;
}

#[cfg(kani)]
mod proofs;

/// 試験の窓の面と状態。
#[cfg(test)]
pub(crate) fn scene(format: Format, size: Size<u32>) -> (Frame, crate::state::Groups) {
    (Frame::new(format, size), crate::state::Groups::new(format, size))
}

#[cfg(test)]
mod tests;
