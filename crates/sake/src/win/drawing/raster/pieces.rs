//! 三角形を描く範囲で切り、塗る三角形 ([`Piece`]) に分ける。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d9turn.golden の面の全体のハッシュと一致):
//! - 頂点の位置は、描く範囲の端を -1 と 1 とする座標へ写し、範囲の外へ出る三角形はその端で切る。切った点の値は、外の頂点から内の頂点へ
//!   向けて補間する。
//! - 画素の位置へ戻してから 1/256 画素へ、半分は偶数へ丸める。画素の値の平面も、丸めた位置から求める。
//! - 切ってできた多角形は、一番左 (同じなら一番上) の点から扇に分ける。

use super::{Channels, Corner, GRID, edge, shares};
use crate::win::single::trunc_i32;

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
    /// 三頂点の三角形。
    ///
    /// # 契約
    /// - 拒む: 面積が無ければ `None`
    /// - 後: 時計回りの同じ三頂点。初めの頂点は、縦に並べた (同じ高さなら渡した順の) 中の頂点が上と下を結ぶ辺の左に在ればその頂点、右に在れば上の頂点 @test(pieces_start_from_the_left_side) @test(sake::guests d3d9turn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置は [`Corner`] が 2^24 より小さくしている
    #[flux_rs::spec(fn([Spot; _]) -> Option<Self>)]
    pub(super) fn new(mut spots: [Spot; 3]) -> Option<Self> {
        spots.sort_by_key(|Spot { at: [_, y], .. }| *y);
        let [top, middle, bottom] = spots;
        match edge(top.at, bottom.at, middle.at).cmp(&0) {
            std::cmp::Ordering::Greater => Some(Piece { spots: [middle, top, bottom] }),
            std::cmp::Ordering::Less => Some(Piece { spots: [top, middle, bottom] }),
            std::cmp::Ordering::Equal => None,
        }
    }
}

/// 描く範囲の、横か縦の一方。
#[derive(Clone, Copy, Debug)]
struct Axis {
    /// 長さの半分。
    half: f32,
    /// 1 画素の幅 (長さの半分の逆数)。
    scale: f32,
}

impl Axis {
    /// 長さ `len` の範囲。
    ///
    /// # 契約
    /// - 前: `len` は正 @caller
    /// - 後: 0 番の画素の左の端が -1、最後の画素の右の端が 1 @test(sake::guests d3d9turn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも (割るだけ)
    #[flux_rs::spec(fn(u16) -> Self)]
    fn of(len: u16) -> Self {
        let half = f32::from(len) / 2.0;
        Axis { half, scale: 1.0 / half }
    }

    /// 画素の中心を整数とする位置 `at` の、範囲の端を -1 と 1 とする座標。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の順に単精度で求めた値 @test(sake::guests d3d9turn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (引いて掛けるだけ)
    #[flux_rs::spec(fn(&Self, f32) -> f32)]
    fn inward(&self, at: f32) -> f32 {
        ((at + 0.5) - self.half) * self.scale
    }

    /// 座標 `at` の、画素の角を整数とする位置を、1/[`GRID`] 画素を 1 として丸めたもの。
    ///
    /// # 契約
    /// - 後: 最も近い整数で、半分は偶数 @test(sake::guests d3d9turn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (掛けて足すだけ)
    #[flux_rs::spec(fn(&Self, f32) -> f32)]
    fn outward(&self, at: f32) -> f32 {
        ((at * self.half + self.half) * 256.0).round_ties_even()
    }
}

/// 範囲の端を -1 と 1 とする座標に置いた頂点。
#[derive(Clone, Copy, Debug)]
struct Point {
    /// 横と縦の座標。
    at: [f32; 2],
    /// 頂点の値。
    carried: [f32; CARRIED],
}

/// 範囲の端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// 上。
    Top,
    /// 下。
    Bottom,
    /// 左。
    Left,
    /// 右。
    Right,
}

impl Side {
    /// 切る順の全ての端。
    const ALL: [Side; 4] = [Side::Top, Side::Bottom, Side::Left, Side::Right];
}

impl Point {
    /// 端 `side` までの、内を正とする隔たり。
    ///
    /// # 契約
    /// - 後: 端の上で 0、反対の端で 2 @test(cut_pieces_stay_inside_and_cover_the_same_pixels)
    ///
    /// 篩型で絞らない: 座標はどの値でも (足すだけ)
    #[flux_rs::spec(fn(&Self, Side) -> f32)]
    fn depth(&self, side: Side) -> f32 {
        let [x, y] = self.at;
        match side {
            Side::Top => 1.0 + y,
            Side::Bottom => 1.0 - y,
            Side::Left => 1.0 + x,
            Side::Right => 1.0 - x,
        }
    }

    /// 端 `side` の外の自らと内の `inner` を結ぶ辺の、端の上の点。
    ///
    /// # 契約
    /// - 前: 自らは端の外、`inner` は端の内か上 @caller
    /// - 後: 外から内へ向けて補間した座標と値 @test(sake::guests d3d9turn::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Self, Side) -> Self)]
    fn cut(&self, inner: &Self, side: Side) -> Self {
        let outside = self.depth(side);
        let share = outside / (outside - inner.depth(side));
        let mut made = *self;
        for (made, inner) in made.at.iter_mut().chain(&mut made.carried).zip(inner.at.iter().chain(&inner.carried)) {
            *made = share.mul_add(*inner - *made, *made);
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
        let inside = here.depth(side) >= 0.0;
        if inside {
            kept.push(*here);
        }
        match (inside, next.depth(side) >= 0.0) {
            (true, false) => kept.push(next.cut(here, side)),
            (false, true) => kept.push(here.cut(next, side)),
            (true, true) | (false, false) => {}
        }
    }
    kept
}

/// 頂点 `corners` の三角形を、左上から始まる大きさ `size` の範囲で切った、塗る三角形。
///
/// # 契約
/// - 前: `size` はどちらも正 @caller
/// - 後: 範囲の中で元の三角形と同じ所を一度ずつ覆う三角形 @test(cut_pieces_stay_inside_and_cover_the_same_pixels) @test(sake::guests d3d9turn::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Corner; _], [u16; _]) -> Vec<Piece>)]
pub(super) fn pieces(corners: &[Corner; 3], size: [u16; 2]) -> Vec<Piece> {
    let [across, down] = size.map(Axis::of);
    let mut points = corners.map(|Corner { place: [x, y], color, uv: [u, v], .. }| {
        let [blue, green, red, alpha] = shares(color);
        Point { at: [across.inward(x), down.inward(y)], carried: [blue, green, red, alpha, u, v] }
    }).to_vec();
    for side in Side::ALL {
        if points.iter().any(|point| point.depth(side) < 0.0) {
            points = within(&points, side);
        }
    }
    let mut spots: Vec<Spot> = points.iter().map(|Point { at: [x, y], carried: [blue, green, red, alpha, u, v] }| {
        let at = [across.outward(*x), down.outward(*y)];
        Spot { at: at.map(|at| i64::from(trunc_i32(at)).saturating_sub(GRID / 2)), place: at.map(|at| at / 256.0), color: [*blue, *green, *red, *alpha], uv: [*u, *v] }
    }).collect();
    if let [a, b, c] = spots.as_slice() {
        return Piece::new([*a, *b, *c]).into_iter().collect();
    }
    let first = (0..spots.len()).min_by_key(|index| spots.get(*index).map(|spot| spot.at)).unwrap_or(0);
    spots.rotate_left(first);
    let Some((first, rest)) = spots.split_first() else { return Vec::new() };
    rest.windows(2).filter_map(|pair| if let [here, next] = pair { Piece::new([*first, *here, *next]) } else { None }).collect()
}
