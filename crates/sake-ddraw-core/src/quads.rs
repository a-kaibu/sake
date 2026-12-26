//! 矩形の写しの計算: HAL の装置の画素とテクセルが一対一に当たる四角と、矩形の置き直し。
//!
//! 実機 (guest/d3d7halcopy.golden): 同じ大きさのテクスチャを、頂点を半画素ずらした四角で写すと、線形の標本化でも最近傍の標本化でも
//! 描画先はテクセルの色そのものになる。

use sake_raster::geom::Point;
use sake_raster::surface::plane::Rect;

use crate::vertices::fixed;

#[cfg(test)]
mod tests;

/// 写しに使う頂点 (x・y・z・rhw・u・v の f32 のビット) の語の数。
pub const WORDS: usize = 6;

/// テクスチャの大きさ (テクセル)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texture {
    /// 幅。
    pub width: u16,
    /// 高さ。
    pub height: u16,
}

/// 画素の境の半画素手前の座標から、境の番号を求める。
///
/// # 契約
/// - 拒む: 整数から 0.5 を引いた値でないか、整数が i32 に収まらなければ `None` @kani(ddraw_hal_edges_are_half_a_pixel_early)
/// - 後: 座標に 0.5 を足した整数 @kani(ddraw_hal_edges_are_half_a_pixel_early)
///
/// 篩型で絞らない: ビットはどの値でも (NaN と無限も None で返す全関数)
#[must_use]
pub fn pixel_edge(bits: u32) -> Option<i32> {
    let doubled = fixed(bits)?.checked_add(1 << 31)?;
    if doubled & 0xffff_ffff != 0 {
        return None;
    }
    i32::try_from(doubled >> 32).ok()
}

/// テクスチャの座標から、大きさ `size` のテクスチャのテクセルの境の番号を求める。
///
/// # 契約
/// - 拒む: 座標が「0 から `size` までの整数 ÷ `size`」を f32 に丸めた値のどれでもなければ `None` @kani(ddraw_hal_texels_come_back)
/// - 後: その整数 @kani(ddraw_hal_texels_come_back)
///
/// 篩型で絞らない: ビットと大きさはどの値でも (届かなければ None で返す全関数)
#[must_use]
pub fn texel_edge(bits: u32, size: u16) -> Option<u16> {
    let scaled = fixed(bits)?.checked_mul(i128::from(size))?.checked_add(1 << 31)?;
    let at = u16::try_from(scaled >> 32).ok()?;
    let exact = (f32::from(at) / f32::from(size)).to_bits();
    if at <= size && exact == bits { Some(at) } else { None }
}

/// 三角形のストリップの四角 (左上・右上・左下・右下) が、テクスチャの同じ大きさの矩形を写すなら、テクスチャの矩形と描画先の矩形。
///
/// # 契約
/// - 拒む: 奥行と rhw が 1 でない、角が半画素ずれの矩形でない、テクスチャの座標がテクセルの境でない、二つの矩形の大きさが違うか空なら `None` @test(sake_ddraw_core::quads::tests::only_aligned_quads_are_copies)
/// - 後: テクスチャの矩形と描画先の矩形 (描画先からはみ出してもよい) @test(sake_ddraw_core::quads::tests::only_aligned_quads_are_copies) @test(sake_ddraw_core::quads::tests::a_quad_on_the_edges_is_its_two_rects)
///
/// 篩型で絞らない: 頂点の語はどの値でも (届かなければ None で返す全関数)
#[must_use]
pub fn quad(corners: &[[u32; WORDS]; 4], Texture { width, height }: Texture) -> Option<(Rect, Rect)> {
    const ONE: u32 = 0x3f80_0000;
    let [[left, top, ..], _, _, [right, bottom, ..]] = *corners;
    let [[.., from_left, from_top], _, _, [.., from_right, from_bottom]] = *corners;
    let ends = [(left, from_left, top, from_top), (right, from_right, top, from_top), (left, from_left, bottom, from_bottom), (right, from_right, bottom, from_bottom)];
    for (corner, (x, u, y, v)) in corners.iter().zip(ends) {
        if *corner != [x, y, ONE, ONE, u, v] {
            return None;
        }
    }
    let to = Rect { left: pixel_edge(left)?, top: pixel_edge(top)?, right: pixel_edge(right)?, bottom: pixel_edge(bottom)? };
    let from = Rect {
        left: i32::from(texel_edge(from_left, width)?),
        top: i32::from(texel_edge(from_top, height)?),
        right: i32::from(texel_edge(from_right, width)?),
        bottom: i32::from(texel_edge(from_bottom, height)?),
    };
    let (wide, high) = (from.width().filter(|wide| *wide > 0)?, from.height().filter(|high| *high > 0)?);
    if to.width() == Some(wide) && to.height() == Some(high) { Some((from, to)) } else { None }
}

/// 左上を `at` に置いた、`size` と同じ大きさの矩形。右か下が 32 ビットの外なら `None`。
///
/// # 契約
/// - 後: 左上が `at` で、幅と高さが `size` と同じ @test(sake_ddraw_core::quads::tests::a_placed_rect_keeps_its_size)
///
/// 篩型で絞らない: 座標はどの値でも (届かなければ None で返す全関数)
#[must_use]
pub fn placed_at(at: Point<i32>, size: &Rect) -> Option<Rect> {
    let end = |start: i32, side: Option<u32>| start.checked_add(i32::try_from(side?).ok()?);
    Some(Rect { left: at.x, top: at.y, right: end(at.x, size.width())?, bottom: end(at.y, size.height())? })
}

/// 描画先の矩形 `to` へ写すテクスチャの矩形 `from` のうち、描画先の `seen` に当たる部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut {
    /// 写し元の全体。
    pub from: Rect,
    /// 写し先の全体。
    pub to: Rect,
    /// 写し先のうち描く部分。
    pub seen: Rect,
}

impl Cut {
    /// 描く部分に当たるテクスチャの矩形。座標が 32 ビットの外なら `None`。
    ///
    /// # 契約
    /// - 後: `seen` を、`to` の左上から `from` の左上への差だけ動かした矩形 @test(sake_ddraw_core::quads::tests::a_cut_moves_with_the_quad)
    ///
    /// 篩型で絞らない: 座標はどの値でも (届かなければ None で返す全関数)
    #[must_use]
    pub fn source(self) -> Option<Rect> {
        let Cut { from, to, seen } = self;
        seen.moved(Point { x: from.left.checked_sub(to.left)?, y: from.top.checked_sub(to.top)? })
    }
}
