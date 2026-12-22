//! 三角形を描く範囲で切り、塗る三角形 ([`Piece`]) に分ける。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d9turn.golden の面の全体のハッシュと一致):
//! - 頂点の位置は 1/256 画素へ、半分は偶数へ丸める。画素の値の平面も、丸めた位置から求める。
//! - 平面の元 (初めの足し算の基準) は、切らない三角形なら [`super::mesh`] の選ぶ頂点。
//! - 頂点が描く範囲の端を越える三角形は、越えた端だけで、左・右・上・下の順に切る。越えるとは、画素の中心を整数とする位置が
//!   0 より小さいか、幅・高さより大きいこと。座標は範囲の端を -1 と 1 とし、切った点の値は、内の頂点から外の頂点へ向けて、両端の差だけを単精度で
//!   求め、残りを一度だけ丸めて補間する。端までの隔たりも同じように補間し、点の位置は最後に範囲の中へ収める。
//! - 切る多角形は同じ頂点から始め、切ってできた多角形の初めの点から扇に分ける。扇の要が平面の元になる。

use std::num::NonZeroU16;

use super::mesh::Triangle;
use super::{Channels, Corner, GRID, shares};
use crate::win::geom::edge;
use crate::win::single::{narrow, nearest_f32, trunc_i32};

/// 頂点の持つ値 (青・緑・赤・アルファ、テクスチャの横と縦の座標) の数。
const CARRIED: usize = 6;

/// 丸めた位置に置いた、塗る三角形の頂点。
#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    /// 画素の中心を整数とする位置 (1/[`GRID`] 画素)。
    pub(super) at: [i64; 2],
    /// 画素の角を整数とする位置。
    pub(super) place: [f32; 2],
    /// 色 (1 が全て)。
    pub(super) color: Channels<f32>,
    /// テクスチャの座標。
    pub(super) uv: [f32; 2],
}

/// 向きを揃えた、塗る三角形: 面の上で時計回り。初めの頂点が、画素の値の平面の元。
#[derive(Clone, Copy, Debug)]
pub(super) struct Piece {
    /// 頂点。
    pub(super) spots: [Spot; 3],
}

impl Piece {
    /// `base` を平面の元とする、`base`・`here`・`next` の三角形。
    ///
    /// # 契約
    /// - 拒む: 面積が無ければ `None`
    /// - 後: `base` から時計回りの同じ三頂点 @test(pieces_go_clockwise_from_their_base) @test(sake::guests d3d9turn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置は [`Corner`] が 2^24 より小さくしている
    #[flux_rs::spec(fn(Spot, Spot, Spot) -> Option<Self>)]
    pub(super) fn new(base: Spot, here: Spot, next: Spot) -> Option<Self> {
        match edge(base.at, here.at, next.at).cmp(&0) {
            std::cmp::Ordering::Greater => Some(Piece { spots: [base, here, next] }),
            std::cmp::Ordering::Less => Some(Piece { spots: [base, next, here] }),
            std::cmp::Ordering::Equal => None,
        }
    }

    /// 多角形 `spots` を初めの点から扇に分けた、面積のある三角形。
    ///
    /// # 契約
    /// - 後: 三角形の平面の元は多角形の初めの点 @test(cut_pieces_stay_inside_and_cover_the_same_pixels)
    ///
    /// 篩型で絞らない: 点の数はどの値でも (二つより少なければ空)
    #[flux_rs::spec(fn(&[Spot]) -> Vec<Self>)]
    fn fan(spots: &[Spot]) -> Vec<Self> {
        let Some((base, rest)) = spots.split_first() else { return Vec::new() };
        rest.windows(2).filter_map(|pair| if let [here, next] = pair { Piece::new(*base, *here, *next) } else { None }).collect()
    }
}

/// 描く範囲の、横か縦の一方。
#[derive(Clone, Copy, Debug)]
pub(super) struct Axis {
    /// 長さ。
    len: f32,
    /// 長さの半分。
    half: f32,
    /// 1 画素の幅 (長さの半分の逆数)。
    scale: f32,
}

impl Axis {
    /// 長さ `len` の範囲。
    ///
    /// # 契約
    /// - 後: 0 番の画素の左の端が -1、最後の画素の右の端が 1 @test(sake::guests d3d9turn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 正の長さはどの値でも (割るだけ)
    #[flux_rs::spec(fn(NonZeroU16) -> Self)]
    pub(super) fn of(len: NonZeroU16) -> Self {
        let len = f32::from(len.get());
        let half = len / 2.0;
        Axis { len, half, scale: 1.0 / half }
    }

    /// 画素の中心を整数とする位置 `at` の、範囲の端を -1 と 1 とする座標。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の順に単精度で求めた値 @test(sake::guests d3d9turn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (引いて掛けるだけ)
    #[flux_rs::spec(fn(Self, f32) -> f32)]
    pub(super) fn inward(self, at: f32) -> f32 {
        ((at + 0.5) - self.half) * self.scale
    }

    /// 座標 `at` を範囲の中へ収めた、画素の角を整数とする位置を、1/[`GRID`] 画素を 1 として丸めたもの。
    ///
    /// # 契約
    /// - 後: 0 から範囲の長さまでの最も近い整数で、半分は偶数 @test(sake::guests d3d9turn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (収めて掛けて足すだけ)
    #[flux_rs::spec(fn(Self, f32) -> f32)]
    fn outward(self, at: f32) -> f32 {
        ((at.clamp(-1.0, 1.0) * self.half + self.half) * 256.0).round_ties_even()
    }
}

/// 範囲の端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// 左。
    Left,
    /// 右。
    Right,
    /// 上。
    Top,
    /// 下。
    Bottom,
}

impl Side {
    /// 切る順の全ての端。
    pub(super) const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

    /// 端ごとの値の並び `depths` の、この端の値。
    ///
    /// # 契約
    /// - 後: 切る順の、この端の番号の値 @test(cut_pieces_stay_inside_and_cover_the_same_pixels)
    ///
    /// 篩型で絞らない: 値はどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Self, &[f32; _]) -> f32)]
    const fn of(self, [left, right, top, bottom]: &[f32; 4]) -> f32 {
        match self {
            Side::Left => *left,
            Side::Right => *right,
            Side::Top => *top,
            Side::Bottom => *bottom,
        }
    }

    /// 頂点 `corner` が、範囲 `axes` のこの端を越えるか。
    ///
    /// # 契約
    /// - 後: 左と上は 0 より前、右と下は最後の画素の次の中心より後なら真 @test(only_the_passed_sides_cut) @test(sake::guests d3d9turn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置と範囲はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, &Corner, &[Axis; _]) -> bool)]
    pub(super) fn passed(self, corner: &Corner, [across, down]: &[Axis; 2]) -> bool {
        let [x, y] = corner.place;
        match self {
            Side::Left => x < 0.0,
            Side::Right => x > across.len,
            Side::Top => y < 0.0,
            Side::Bottom => y > down.len,
        }
    }
}

/// 切る多角形の頂点。
#[derive(Clone, Copy, Debug)]
struct Point {
    /// 1/[`GRID`] 画素を 1 として丸めた、画素の角を整数とする位置。切ってできた点は、切り終えてから求める。
    given: Option<[f32; 2]>,
    /// 範囲の端を -1 と 1 とする、横と縦の座標。
    at: [f32; 2],
    /// 端 ([`Side::ALL`] の順) までの、内を正とする隔たり。
    depths: [f32; 4],
    /// 頂点の値。
    carried: [f32; CARRIED],
}

impl Point {
    /// 自らと、端 `side` の外の `outer` を結ぶ辺の、端の上の点。
    ///
    /// # 契約
    /// - 前: 自らは端の内か上、`outer` は端の外 @caller
    /// - 後: 冒頭の規則の順に補間した座標・隔たり・値 @test(sake::guests d3d9turn::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Self, Side) -> Self)]
    fn cut(&self, outer: &Self, side: Side) -> Self {
        let inside = side.of(&self.depths);
        let (share, whole) = (f64::from(inside), f64::from(inside - side.of(&outer.depths)));
        let between = |from: f32, to: f32| narrow(f64::from(from) + share * f64::from(to - from) / whole);
        let mut made = Point { given: None, ..*self };
        let pairs = made.at.iter_mut().zip(&outer.at).chain(made.depths.iter_mut().zip(&outer.depths)).chain(made.carried.iter_mut().zip(&outer.carried));
        for (made, outer) in pairs {
            *made = between(*made, *outer);
        }
        made
    }
}

/// 多角形 `points` の、端 `side` の内の部分。
///
/// # 契約
/// - 後: 回る向きの同じ多角形。内の点はそのまま残り、端を跨ぐ辺ごとに [`Point::cut`] の点が入る @test(cut_pieces_stay_inside_and_cover_the_same_pixels) @test(sake::guests d3d9turn::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Point], Side) -> Vec<Point>)]
fn within(points: &[Point], side: Side) -> Vec<Point> {
    let mut kept = Vec::with_capacity(points.len().saturating_add(1));
    for (here, next) in points.iter().zip(points.iter().cycle().skip(1)) {
        let inside = side.of(&here.depths) >= 0.0;
        if inside {
            kept.push(*here);
        }
        match (inside, side.of(&next.depths) >= 0.0) {
            (true, false) => kept.push(here.cut(next, side)),
            (false, true) => kept.push(next.cut(here, side)),
            (true, true) | (false, false) => {}
        }
    }
    kept
}

/// 三角形 `triangle` をその範囲で切った、塗る三角形。
///
/// # 契約
/// - 後: 範囲の中で元の三角形と同じ所を一度ずつ覆う三角形 @test(cut_pieces_stay_inside_and_cover_the_same_pixels) @test(sake::guests d3d9turn::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Triangle) -> Vec<Piece>)]
pub(super) fn pieces(triangle: &Triangle) -> Vec<Piece> {
    let (corners, axes) = (triangle.corners(), triangle.axes());
    let [across, down] = axes;
    let mut points = corners.map(|Corner { x, y, place: [left, top], color, uv: [u, v], .. }| {
        let [blue, green, red, alpha] = shares(color);
        let at @ [x_at, y_at] = [across.inward(left), down.inward(top)];
        Point {
            given: Some([x, y].map(|at| nearest_f32(at.saturating_add(GRID / 2)))),
            at,
            depths: [1.0 + x_at, 1.0 - x_at, 1.0 + y_at, 1.0 - y_at],
            carried: [blue, green, red, alpha, u, v],
        }
    }).to_vec();
    for side in Side::ALL {
        if corners.iter().any(|corner| side.passed(corner, axes)) {
            points = within(&points, side);
        }
    }
    let spots: Vec<Spot> = points.iter().map(|Point { given, at: [x, y], carried: [blue, green, red, alpha, u, v], .. }| {
        let at = given.unwrap_or_else(|| [across.outward(*x), down.outward(*y)]);
        Spot { at: at.map(|at| i64::from(trunc_i32(at)).saturating_sub(GRID / 2)), place: at.map(|at| at / 256.0), color: [*blue, *green, *red, *alpha], uv: [*u, *v] }
    }).collect();
    Piece::fan(&spots)
}

#[cfg(test)]
mod tests;
