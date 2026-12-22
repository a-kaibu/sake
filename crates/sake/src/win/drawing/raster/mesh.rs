//! 一度の描画の頂点の並び ([`Mesh`]) から、描く三角形 ([`Triangle`]) を作る。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d9turn.golden の面の全体のハッシュと一致):
//! - 三角形の画素の値の平面の元は、持っている位置の横が一番小さく、同じなら縦が一番小さい頂点。
//! - 頂点は初めは画素の位置を持つ。端を越える頂点のある三角形 ([`Side::passed`]) を描くと、その三頂点の持つ位置は、範囲の端を -1 と 1 とし
//!   上を正とする座標に替わる。帯と扇の続く三角形は、その頂点を分け持つので、替わった位置と画素の位置を比べる。
//! - 三頂点とも同じ端を越える三角形は何も描かず、位置も替えない。

use std::num::NonZeroU16;

use super::pieces::{Axis, Side};
use super::Corner;
use crate::win::geom::{Rect, edge};

/// 描く三角形。[`Mesh`] だけが作る。
#[derive(Clone, Copy, Debug)]
pub(in crate::win) struct Triangle {
    /// 渡された向きに回る頂点。初めの頂点が、画素の値の平面の元。
    corners: [Corner; 3],
    /// 描く先の横と縦の範囲。
    axes: [Axis; 2],
}

impl Triangle {
    /// 頂点。
    ///
    /// # 契約
    /// - 後: 平面の元から始まる三頂点 @test(cut_corners_keep_their_clip_places)
    #[flux_rs::spec(fn(&Self) -> &[Corner; _])]
    pub(super) const fn corners(&self) -> &[Corner; 3] {
        &self.corners
    }

    /// 描く先の範囲。
    ///
    /// # 契約
    /// - 後: 横と縦の範囲 @test(only_the_passed_sides_cut)
    #[flux_rs::spec(fn(&Self) -> &[Axis; _])]
    pub(super) const fn axes(&self) -> &[Axis; 2] {
        &self.axes
    }
}

/// 頂点と、平面の元を選ぶときに比べる位置。
#[derive(Clone, Copy, Debug)]
struct Kept {
    /// 頂点。
    corner: Corner,
    /// 比べる位置。
    rank: [f32; 2],
}

/// 位置 `ranks` のうち、横が一番小さく、同じなら縦が一番小さいものの番号。
///
/// # 契約
/// - 後: 0 から 2 で、どの位置もその位置より前でなく、同じ位置なら先の番号 @kani(d3d9_plane_bases)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
#[flux_rs::spec(fn([[f32; _]; _]) -> usize)]
fn least([a, b, c]: [[f32; 2]; 3]) -> usize {
    let before = |[x, y]: [f32; 2], [other_x, other_y]: [f32; 2]| x < other_x || (x == other_x && y < other_y);
    if before(c, a) && before(c, b) {
        2
    } else if before(b, a) {
        1
    } else {
        0
    }
}

/// 一度の描画の頂点の並び。三角形は描く順に取り出す。
#[derive(Clone, Debug)]
pub(in crate::win) struct Mesh {
    /// 頂点。
    kept: Vec<Kept>,
    /// 描く先の横と縦の範囲。
    axes: [Axis; 2],
}

impl Mesh {
    /// 面の左上から範囲 `clip` の右下までに描く、頂点 `corners` の並び。
    ///
    /// # 契約
    /// - 前: `clip` は面の中なので、右と下は 16 ビットに収まる @caller
    /// - 拒む: `clip` の右か下が 0 なら `None`
    /// - 後: 頂点はどれも画素の位置を持つ @test(cut_corners_keep_their_clip_places)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (空なら拒む)
    #[flux_rs::spec(fn(&[Corner], Rect<u32>) -> Option<Self>)]
    pub(in crate::win) fn new(corners: &[Corner], clip: Rect<u32>) -> Option<Self> {
        let len = |end: u32| Some(Axis::of(NonZeroU16::new(u16::try_from(end).ok()?)?));
        let axes = [len(clip.right)?, len(clip.bottom)?];
        // 0 を足すと、-0 は 0 になる。
        let kept = corners.iter().map(|corner| Kept { corner: *corner, rank: corner.place.map(|at| at + 0.0) }).collect();
        Some(Mesh { kept, axes })
    }

    /// 頂点 `numbers` の次の三角形。`back` が偽なら、面の上で反時計回りの三角形は描かない (D3DCULL_CCW)。
    ///
    /// # 契約
    /// - 拒む: 頂点が足りないか、面積が無いか、反時計回りで `back` が偽なら `None`
    /// - 後: 冒頭の規則の平面の元から始まる、同じ向きの三頂点 @test(cut_corners_keep_their_clip_places) @test(sake::guests d3d9turn::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置は [`crate::win::d3d9`] が 2^24 より小さくしている
    #[flux_rs::spec(fn(&mut Self, [usize; _], bool) -> Option<Triangle>)]
    pub(in crate::win) fn triangle(&mut self, numbers: [usize; 3], back: bool) -> Option<Triangle> {
        let [a, b, c] = numbers.map(|number| self.kept.get(number).copied());
        let chosen = [a?, b?, c?];
        let mut corners = chosen.map(|kept| kept.corner);
        corners.rotate_left(least(chosen.map(|kept| kept.rank)));
        let passed = Side::ALL.map(|side| corners.map(|corner| side.passed(&corner, &self.axes)));
        if passed.iter().flatten().any(|out| *out) && !passed.contains(&[true; 3]) {
            let [across, down] = self.axes;
            for number in numbers {
                if let Some(Kept { corner: Corner { place: [x, y], .. }, rank }) = self.kept.get_mut(number) {
                    *rank = [across.inward(*x), 0.0 - down.inward(*y)];
                }
            }
        }
        let [a, b, c] = &corners;
        let area = edge([a.x, a.y], [b.x, b.y], [c.x, c.y]);
        (area > 0 || (area < 0 && back)).then_some(Triangle { corners, axes: self.axes })
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
