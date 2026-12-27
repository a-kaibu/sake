//! Clear の計算: 受ける旗、塗る範囲、画素と深度の塗り。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 矩形はビューポートと描く先の中だけを塗る。

#[cfg(test)]
mod tests;

use super::image::packing;
use super::pipeline::D24S8;
use super::state::{Key, State};
use super::update::Written;
use sake_raster::geom::Rect;

/// D3DCLEAR_TARGET。
pub const TARGET: u32 = 1;
/// D3DCLEAR_ZBUFFER。
pub const ZBUFFER: u32 = 2;
/// D3DCLEAR_STENCIL。
pub const STENCIL: u32 = 4;

/// Clear の旗と、深度の面の形式 (無ければ `None`)。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// D3DCLEAR_* の旗。
    pub flags: u32,
    /// 深度の面の D3DFORMAT。
    pub depth: Option<u32>,
}

impl Asked {
    /// この旗を受けるか。
    ///
    /// # 契約
    /// - 後: 知られた旗だけが一つはあり、深度は深度の面のあるとき、ステンシルは D24S8 のときだけ真 @test(sake_d3d9_core::d3d8::clear::tests::only_surfaces_that_exist_are_cleared)
    ///
    /// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
    #[must_use]
    pub const fn takes(self) -> bool {
        let Asked { flags, depth } = self;
        let known = flags != 0 && flags & !(TARGET | ZBUFFER | STENCIL) == 0;
        known && (flags & ZBUFFER == 0 || depth.is_some()) && (flags & STENCIL == 0 || matches!(depth, Some(D24S8)))
    }
}

/// 状態 `state` のビューポートの、描く先の範囲 `bounds` の中の部分。
///
/// # 契約
/// - 後: ビューポートと描く先の重なり @test(sake_d3d9_core::d3d8::clear::tests::the_window_is_the_viewport_inside_the_target)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[must_use]
pub fn window(state: &State, bounds: Rect<u32>) -> Rect<u32> {
    let word = |at| state.word(Key::Viewport, at);
    let view = Rect { left: word(0), top: word(1), right: word(0).saturating_add(word(2)), bottom: word(1).saturating_add(word(3)) };
    view.intersect(bounds)
}

/// ゲストの配列の中の一つ (D3DRECT と POINT)。
#[derive(Clone, Copy, Debug)]
pub struct Listed {
    /// 並びの先頭の番地。
    pub base: u32,
    /// 何番目か。
    pub index: u32,
    /// 一つのバイト数。
    pub size: u32,
}

impl Listed {
    /// その番地。
    ///
    /// # 契約
    /// - 拒む: 32 ビットの番地に収まらなければ `None`
    /// - 後: 先頭から一つのバイト数ずつ @test(sake_d3d9_core::d3d8::clear::tests::items_follow_each_other)
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    #[must_use]
    pub fn address(self) -> Option<u32> {
        self.index.checked_mul(self.size).and_then(|skip| self.base.checked_add(skip))
    }
}

/// D3DRECT `rect` の、`window` の中の部分。
///
/// # 契約
/// - 後: 負の端は 0 にして `window` と重ねる @test(sake_d3d9_core::d3d8::clear::tests::a_rect_is_cut_to_the_window)
///
/// 篩型で絞らない: 引数はどの値でも (全ての値で定まる)
#[must_use]
pub fn clipped(rect: Rect<i32>, window: Rect<u32>) -> Rect<u32> {
    let edge = |at: i32| at.max(0).cast_unsigned();
    Rect { left: edge(rect.left), top: edge(rect.top), right: edge(rect.right), bottom: edge(rect.bottom) }.intersect(window)
}

/// 画素 `into` の矩形 `part` を、画素 `pixel` で塗る。
///
/// # 契約
/// - 拒む: 並びの外へ出れば `None`
/// - 後: 矩形の全ての画素が `pixel` で、外は変わらない @test(sake_d3d9_core::d3d8::clear::tests::paint_fills_only_the_part) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: into
/// - 失敗: 変えうる into — 途中の行まで塗って止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[must_use]
pub fn paint(into: Written<'_>, part: Rect<u32>, pixel: &[u8]) -> Option<()> {
    let Written { pixels, shape } = into;
    let (pitch, _) = shape.rows()?;
    let bytes = packing(shape.format)?.bytes;
    if part.is_empty() {
        return Some(());
    }
    let row = pixel.repeat(usize::try_from(part.right.checked_sub(part.left)?).ok()?);
    for y in part.top..part.bottom {
        let start = usize::try_from(y.checked_mul(pitch)?.checked_add(part.left.checked_mul(bytes)?)?).ok()?;
        pixels.get_mut(start..start.checked_add(row.len())?)?.copy_from_slice(&row);
    }
    Some(())
}

/// 深度の面を塗る旗と値。
#[derive(Clone, Copy, Debug)]
pub struct DepthClear {
    /// D3DCLEAR_* の旗。
    pub flags: u32,
    /// 面の細かさに直した深度。
    pub deep: u32,
    /// ステンシルの値。
    pub stencil: u32,
}

/// 深度の面の画素の、変える桁と塗る語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buried {
    /// 変える桁。
    pub bits: u32,
    /// 塗る語 (深度は上の 24 桁、ステンシルは下の 8 桁)。
    pub word: u32,
}

impl DepthClear {
    /// 旗の選ぶ桁と、その語。
    ///
    /// # 契約
    /// - 後: ZBUFFER は上の 24 桁、STENCIL は下の 8 桁 @test(sake_d3d9_core::d3d8::clear::tests::the_flags_pick_the_bits_that_change)
    ///
    /// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
    #[must_use]
    pub const fn buried(self) -> Buried {
        let depth = if self.flags & ZBUFFER == 0 { 0 } else { !0xFF };
        let stencil = if self.flags & STENCIL == 0 { 0 } else { 0xFF };
        Buried { bits: depth | stencil, word: (self.deep << 8) | (self.stencil & 0xFF) }
    }
}

/// 深度の面の画素の並びと、一行の画素の数。
#[derive(Debug)]
pub struct Depths<'a> {
    /// 画素。
    pub pixels: &'a mut [u32],
    /// 一行の画素の数。
    pub width: u32,
}

/// 深度の面の矩形 `parts` を塗る。
///
/// # 契約
/// - 後: 矩形の画素の変える桁だけが塗る語の桁になる @test(sake_d3d9_core::d3d8::clear::tests::bury_changes_only_the_chosen_bits) @test(sake::guests d3d8scene::the_default_host_matches_windows)
/// - 変える: depths
///
/// 篩型で絞らない: 引数はどの値でも (外の画素は無い)
pub fn bury(depths: Depths<'_>, parts: &[Rect<u32>], Buried { bits, word }: Buried) {
    let Depths { pixels, width } = depths;
    let index = |at: u32| usize::try_from(at).ok();
    for part in parts.iter().filter(|part| !part.is_empty()) {
        for y in part.top..part.bottom {
            let row = y.checked_mul(width).and_then(|start| Some(index(start.checked_add(part.left)?)?..index(start.checked_add(part.right)?)?));
            if let Some(row) = row.and_then(|row| pixels.get_mut(row)) {
                for pixel in row {
                    *pixel = (*pixel & !bits) | (word & bits);
                }
            }
        }
    }
}
