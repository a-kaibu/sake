//! 装置の文脈の DrawImage にビットマップを渡したときの判定。guest/d2dimage.golden で測った。
//!
//! 測った画素を全て再現できるのは、変換が平行移動だけで、ビットマップの画素が描画先の画素にちょうど重なる置き方である。
//! 他の置き方は画素の縁の混ぜ方が分かっていないので断る。

use sake_vector::blit::Composite;
use sake_vector::matrix::Matrix;
use sake_vector::real::Real;

#[cfg(test)]
mod tests;

/// D2D1_COMPOSITE_MODE の数。
const COMPOSITES: u32 = 13;
/// D2D1_INTERPOLATION_MODE の数。
const INTERPOLATIONS: u32 = 6;
/// D2D1_INTERPOLATION_MODE_LINEAR。整数の置き方では最も近い画素 (0) と同じ画素になる。
const LINEAR: u32 = 1;
/// 整数の置き方として扱う座標の大きさの限り。
const FAR: f32 = 1_000_000.0;

/// DrawImage の引数の番号。
#[derive(Clone, Copy, Debug)]
pub struct Numbers {
    /// D2D1_INTERPOLATION_MODE。
    pub interpolation: u32,
    /// D2D1_COMPOSITE_MODE。
    pub composite: u32,
}

/// 番号の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// この重ね方で描く。
    Draw(Composite),
    /// 範囲の外の番号: EndDraw の E_INVALIDARG。
    Invalid,
    /// 測っていない補間の方式 (2 から 5)。
    Interpolation,
    /// 測っていない重ね方 (BOUNDED_SOURCE_COPY と MASK_INVERT)。
    Unmeasured,
}

/// 補間の方式と重ね方 `numbers` の答え。
///
/// # 契約
/// - 後: 範囲の外の番号は `Invalid`、他の 2 以上の補間は `Interpolation`、11 と 12 の重ね方は `Unmeasured`、他は `Draw` @test(sake_d2d1_core::image::tests::numbers_pick_the_composite) @test(sake::guests d2dimage::the_default_host_matches_windows)
#[must_use]
pub fn asked(numbers: Numbers) -> Asked {
    let Numbers { interpolation, composite } = numbers;
    if interpolation >= INTERPOLATIONS || composite >= COMPOSITES {
        return Asked::Invalid;
    }
    if interpolation > LINEAR {
        return Asked::Interpolation;
    }
    match Composite::ALL.get(sake_mem::guest::host_len(composite)) {
        Some(how) => Asked::Draw(*how),
        None => Asked::Unmeasured,
    }
}

/// 置き方の値。
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    /// DIP から描画先の画素への行列。
    pub matrix: Matrix,
    /// ビットマップの 1 DIP の画素の数。
    pub scale: [Real; 2],
    /// 描画先でのずらし (DIP)。
    pub offset: [Real; 2],
    /// 描くビットマップの範囲の左、上、右、下 (DIP)。無ければ全体。
    pub rectangle: Option<[Real; 4]>,
    /// ビットマップの画素の幅と高さ。
    pub pixels: [u32; 2],
}

/// [`sake_vector::blit::Blit`] の置く所と描く範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aligned {
    /// ビットマップの画素 (0, 0) が重なる描画先の画素。
    pub origin: [i32; 2],
    /// 描くビットマップの画素の左、上、右、下。
    pub part: [i32; 4],
}

/// `value` が整数ならその数。
fn whole(value: Real) -> Option<i32> {
    let down = value.floored();
    (Real::from_int(down).equals(value) && value.abs().below(Real::of(FAR))).then_some(down)
}

/// 画素がちょうど重なる置き方。
///
/// # 契約
/// - 後: 行列が平行移動と、ビットマップの点の数と同じ拡大だけで、置く所と範囲が整数の画素ならその値、他は `None` @test(sake_d2d1_core::image::tests::only_whole_pixels_are_aligned) @test(sake::guests d2dimage::the_default_host_matches_windows)
#[must_use]
pub fn aligned(placement: Placement) -> Option<Aligned> {
    let Placement { matrix: [xx, xy, yx, yy, x, y], scale: [across, down], offset: [left, top], rectangle, pixels: [width, height] } = placement;
    if !(xy.is_zero() && yx.is_zero() && xx.equals(across) && yy.equals(down)) {
        return None;
    }
    let part = match rectangle {
        Some([near, above, far, below]) => {
            // 左右と上下が逆の範囲は、入れ替えた範囲になる (guest/d2dimage.golden の {3, 3, 1, 1})。
            let [near, far] = [whole(near * across)?, whole(far * across)?];
            let [above, below] = [whole(above * down)?, whole(below * down)?];
            [near.min(far), above.min(below), near.max(far), above.max(below)]
        }
        None => [0, 0, i32::try_from(width).ok()?, i32::try_from(height).ok()?],
    };
    let [near, above, _, _] = part;
    let origin = [whole(left * xx + x)?.checked_sub(near)?, whole(top * yy + y)?.checked_sub(above)?];
    Some(Aligned { origin, part })
}
