//! 線の端に付ける矢じりの形 (guest/gdipcua.golden)。

use sake_vector::real::Real;

use crate::Point;
use crate::cap::{Arrow, Cap, Shape};

/// 矢じりの寸法に掛けるペンの太さの最小。
const LEAST: Real = Real::of(2.0);

impl Cap {
    /// 塗る切れ込みの無い矢じりで、倍率が 1 の端ならその形。
    ///
    /// # 契約
    /// - 後: 上の端だけ `Some` @proptest(sake_gdiplus_rules::cap::tests::only_a_plain_filled_arrow_is_a_head)
    #[must_use]
    pub const fn head(&self) -> Option<Arrow> {
        match self.shape {
            Shape::Arrow(arrow) if arrow.filled != 0 && arrow.middle.equals(Real::ZERO) && self.scale.equals(Real::ONE) => Some(arrow),
            Shape::Arrow(_) | Shape::Paths => None,
        }
    }
}

/// 太さ `width` の線の、`from` から `tip` へ向く端の矢じり `arrow`。三角の角と、線の本体の終わりの点を返す。
/// 寸法は太さ (2 より細ければ 2) 倍し、本体は高さを幅で割った数の太さ倍だけ短くする。長さの無い線は `None`。
///
/// # 契約
/// - 拒む: 長さが 0 の線は `None`
/// - 後: 上の三角と点 @test(sake::guests gdipcua::the_default_host_matches_windows)
#[must_use]
pub fn headed(arrow: Arrow, width: Real, [from, tip]: [Point; 2]) -> Option<([Point; 3], Point)> {
    let (across, down) = (tip.x - from.x, tip.y - from.y);
    let length = (across * across + down * down).root();
    if length.is_zero() {
        return None;
    }
    let (x, y) = (across / length, down / length);
    let size = width.larger(LEAST);
    let back = |by: Real| Point { x: tip.x - x * by, y: tip.y - y * by };
    let base = back(arrow.height * size);
    let half = arrow.width * size * Real::HALF;
    let side = |by: Real| Point { x: base.x - y * by, y: base.y + x * by };
    let inset = if arrow.width.is_zero() { Real::ZERO } else { arrow.height / arrow.width };
    Some(([tip, side(half), side(-half)], back(inset * size)))
}
