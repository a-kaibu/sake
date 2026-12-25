//! 矩形のグラデーション (GRADIENT_FILL_RECT_H・RECT_V) の色の歩み。

use super::{Corner, Span, Sum, advance};
use crate::division::floor_div;
use crate::geom::Rect;

/// 塗る一つの矩形。
#[derive(Clone, Copy, Debug)]
pub struct Ramp {
    /// 塗る矩形 (右と下を含まない)。
    area: Rect<i64>,
    /// 左上の画素の色の足し込み。
    start: Sum,
    /// 右へ一画素の歩み。
    across: Sum,
    /// 下へ一画素の歩み。
    down: Sum,
}

/// 二つの頂点を向かい合う角にした矩形の色の歩み。`vertical` なら色は y だけで、他は x だけで変わる。
///
/// 色が変わる向きで座標の小さい方の頂点の色から始める。一画素の歩みは `floor((終わり - 始め) * 2^40 / 長さ)` で、
/// 切り捨てた歩みを足すので、ちょうど次の値になる位置は一つ下の値になることがある。
///
/// # 契約
/// - 後: 上の通り。幅か高さが 0 なら面積の無い矩形 @test(a_ramp_adds_truncated_steps) @test(sake::guests gradrect::the_default_host_matches_windows)
#[must_use]
pub fn rectangle([first, second]: [Corner; 2], vertical: bool) -> Ramp {
    let along = |corner: &Corner| i64::from(if vertical { corner.y } else { corner.x });
    let (from, to) = if along(&first) <= along(&second) { (first, second) } else { (second, first) };
    let [(x0, y0), (x1, y1)] = [first, second].map(|corner| (i64::from(corner.x), i64::from(corner.y)));
    let area = Rect { left: x0.min(x1), top: y0.min(y1), right: x0.max(x1), bottom: y0.max(y1) };
    let length = along(&to).wrapping_sub(along(&from));
    let mut start: Sum = [0; 4];
    let mut step: Sum = [0; 4];
    for ((start, step), (&first, &last)) in start.iter_mut().zip(step.iter_mut()).zip(from.color.iter().zip(to.color.iter())) {
        // Windows は値の上の 8 ビットが 48〜55 ビット目に来る位置で足す。三角形と同じ 56〜63 ビット目に 8 つずらす。
        let delta = i64::from(last).wrapping_sub(i64::from(first)).wrapping_shl(40);
        *start = u64::from(first) << 48;
        *step = if length > 0 { floor_div(delta, length).cast_unsigned() << 8 } else { 0 };
    }
    let (across, down) = if vertical { ([0; 4], step) } else { (step, [0; 4]) };
    Ramp { area, start, across, down }
}

impl Ramp {
    /// 塗る矩形 (右と下を含まない)。
    ///
    /// # 契約
    /// - 後: 二つの頂点の座標の最小から最大まで @test(a_ramp_adds_truncated_steps)
    #[must_use]
    pub const fn area(&self) -> Rect<i64> {
        self.area
    }

    /// 行 `y` の区間。
    ///
    /// # 契約
    /// - 後: 矩形の左の端から右の端まで。色は左上の画素から `y - top` 回下へ進んだもの @test(a_ramp_adds_truncated_steps) @test(sake::guests gradrect::the_default_host_matches_windows)
    #[must_use]
    pub fn span(&self, y: i64) -> Span {
        let color = advance(self.start, &self.down, y.wrapping_sub(self.area.top));
        Span { left: self.area.left, right: self.area.right, color, step: self.across }
    }
}
