//! 三角形を描く先の中へ切る。線は [`super::segment`] が切る。
//!
//! 節: D3D9.RASTER.CLIP・CLIP8・CLIP8SIDE (変換した頂点は、外へ出た辺だけを、画素の中心から半画素の外で左・右・上・下の順に切り、切った多角形を帯に
//! 分ける)、D3D9.DRAW.XYZ.CLIP (変換する頂点は切り取りの空間で切り、扇に分ける)、D3D8.CLIP.DEPTH (手前と奥は、左右と上下より先に切る)。

use super::cover::{places, snap};
use super::vertex::{Values, View};

/// 切る多角形の頂点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Corner<P> {
    /// 位置。
    pub(super) place: P,
    /// 補間する値。
    pub(super) values: Values,
}

/// 画面の頂点と、切って作ったものかの印。
type Marked = (Corner<[f32; 2]>, bool);

/// 切る辺。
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
    /// 手前。
    Near,
    /// 奥。
    Far,
}

/// 横と縦の、切る順の辺。
pub(super) const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];
/// 奥行の、切る順の面。
pub(super) const DEPTHS: [Side; 2] = [Side::Near, Side::Far];

impl Side {
    /// 切り取りの空間の位置の、この辺からの隔たり。
    ///
    /// # 契約
    /// - 後: 内なら 0 以上 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(Self, [f32; _]) -> f32)]
    pub(super) fn beyond(self, [x, y, z, w]: [f32; 4]) -> f32 {
        match self {
            Side::Left => w + x,
            Side::Right => w - x,
            Side::Top => w + y,
            Side::Bottom => w - y,
            Side::Near => z,
            Side::Far => w - z,
        }
    }
}

/// `a` から `b` への割合 `t` の値。
///
/// # 契約
/// - 後: 差に割合を掛けて足した単精度の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(f32, f32, f32) -> f32)]
pub(super) fn along(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 切り取りの空間の頂点 `a` から `b` への割合 `t` の頂点。
///
/// # 契約
/// - 後: 位置と値の [`along`] @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(&Corner<[f32; _]>, &Corner<[f32; _]>, f32) -> Corner<[f32; _]>)]
pub(super) fn between(a: &Corner<[f32; 4]>, b: &Corner<[f32; 4]>, t: f32) -> Corner<[f32; 4]> {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a.place, b.place);
    Corner { place: [along(ax, bx, t), along(ay, by, t), along(az, bz, t), along(aw, bw, t)], values: a.values.joined(&b.values, |a, b| along(a, b, t)) }
}

/// 大きさ `view` の画面の、画素の中心から半画素の外の端が、切り取りの空間の端に重なるように動かした頂点。
///
/// # 契約
/// - 後: 右と下へ半画素だけ動いた位置 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(Corner<[f32; _]>, &View) -> Corner<[f32; _]>)]
pub(super) fn shifted(Corner { place: [x, y, z, w], values }: Corner<[f32; 4]>, view: &View) -> Corner<[f32; 4]> {
    Corner { place: [x + w / f32::from(view.width), y - w / f32::from(view.height), z, w], values }
}

/// 頂点と辺からの隔たりの並び `polygon` の多角形を、隔たりが負の側で切る。`between` は、頂点から次の頂点への割合の頂点。
///
/// # 契約
/// - 後: 隔たりが 0 以上の頂点と、辺をまたぐ所に作った頂点の並び @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[(C, f32)], B) -> Vec<C>)]
fn cut<C: Copy, B: Fn(&C, &C, f32) -> C>(polygon: &[(C, f32)], between: B) -> Vec<C> {
    let mut made = Vec::with_capacity(polygon.len().saturating_add(1));
    for (at, after) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
        let ((corner, here), (next, there)) = (*at, *after);
        if here >= 0.0 {
            made.push(corner);
        }
        if (here >= 0.0) != (there >= 0.0) {
            made.push(between(&corner, &next, here / (here - there)));
        }
    }
    made
}

/// 切り取りの空間の多角形 `polygon` を、辺 `side` で切る。`between` は二つの頂点の間の頂点。
///
/// # 契約
/// - 後: 辺の内の部分 @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Corner<[f32; _]>], Side, B) -> Vec<Corner<[f32; _]>>)]
fn trimmed<B: Fn(&Corner<[f32; 4]>, &Corner<[f32; 4]>, f32) -> Corner<[f32; 4]>>(polygon: &[Corner<[f32; 4]>], side: Side, between: B) -> Vec<Corner<[f32; 4]>> {
    let measured: Vec<(Corner<[f32; 4]>, f32)> = polygon.iter().map(|corner| (*corner, side.beyond(corner.place))).collect();
    cut(&measured, between)
}

/// 切り取りの空間の三角形 `corners` の、手前と奥の面の間の多角形。
///
/// # 契約
/// - 後: 切る面ごとに、最後の頂点から始めて切った多角形。作った頂点の色と反射の色は 8 ビットへ丸める @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[Corner<[f32; _]>; _]) -> Vec<Corner<[f32; _]>>)]
pub(super) fn in_depth(corners: &[Corner<[f32; 4]>; 3]) -> Vec<Corner<[f32; 4]>> {
    let mut polygon = corners.to_vec();
    for side in DEPTHS {
        if polygon.iter().any(|corner| side.beyond(corner.place) < 0.0) {
            let last = polygon.pop();
            polygon.splice(0..0, last);
            polygon = trimmed(&polygon, side, |a, b, t| {
                let Corner { place, values } = between(a, b, t);
                Corner { place, values: values.rounded() }
            });
        }
    }
    polygon
}

/// 切り取りの空間の三角形 `corners` の、大きさ `view` の画面の中の多角形。
///
/// # 契約
/// - 拒む: どの頂点も左右と上下の端の内にあり、切らなければ `None`
/// - 後: 外に頂点のある辺だけを、[`shifted`] の位置で切った多角形 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[Corner<[f32; _]>; _], &View) -> Option<Vec<Corner<[f32; _]>>>)]
pub(super) fn in_space(corners: &[Corner<[f32; 4]>; 3], view: &View) -> Option<Vec<Corner<[f32; 4]>>> {
    let mut polygon = None;
    for side in SIDES {
        if corners.iter().any(|corner| side.beyond(corner.place) < 0.0) {
            let whole = polygon.unwrap_or_else(|| corners.map(|corner| shifted(corner, view)).to_vec());
            polygon = Some(trimmed(&whole, side, between));
        }
    }
    polygon
}

/// 位置 `places` の三角形が、大きさ `size` の描く先の中に収まるか。
///
/// # 契約
/// - 後: どの頂点も -0.5 から大きさまでなら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[[f32; _]; _], [f32; _]) -> bool)]
pub(super) fn fits(places: &[[f32; 2]; 3], [width, height]: [f32; 2]) -> bool {
    places.iter().all(|[x, y]| (-0.5..=width).contains(x) && (-0.5..=height).contains(y))
}

/// 画面の多角形 `polygon` の、隔たり `inside` が 0 以上の側。
///
/// # 契約
/// - 後: 切ってできた頂点には印が付く @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[Marked], F) -> Vec<Marked>)]
fn behind<F: Fn([f32; 2]) -> f32>(polygon: &[Marked], inside: F) -> Vec<Marked> {
    let measured: Vec<(Marked, f32)> = polygon.iter().map(|marked| (*marked, inside(marked.0.place))).collect();
    cut(&measured, |(a, _), (b, _), t| {
        let ([ax, ay], [bx, by]) = (a.place, b.place);
        (Corner { place: [along(ax, bx, t), along(ay, by, t)], values: a.values.joined(&b.values, |a, b| along(a, b, t)) }, true)
    })
}

/// 画面の三角形 `corners` を大きさ `size` の描く先で切った、1/256 画素へ置き直した三角形の並び。
///
/// # 契約
/// - 後: 外 (負か、大きさを超える) に頂点のある辺だけを、画素の端で切った多角形の、帯の三角形 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[Corner<[f32; _]>; _], [f32; _]) -> Vec<[Corner<[f32; _]>; _]>)]
pub(super) fn on_screen(corners: &[Corner<[f32; 2]>; 3], [width, height]: [f32; 2]) -> Vec<[Corner<[f32; 2]>; 3]> {
    let (right, bottom) = (width - 0.5, height - 0.5);
    let outside = corners.map(|Corner { place: [x, y], .. }| [x < 0.0, x > width, y < 0.0, y > height]);
    let [left, over, top, under] = [0, 1, 2, 3].map(|side: usize| outside.iter().any(|sides| sides.get(side) == Some(&true)));
    let mut polygon: Vec<Marked> = corners.iter().map(|corner| (*corner, false)).collect();
    if left {
        polygon = behind(&polygon, |[x, _]| x + 0.5);
    }
    if over {
        polygon = behind(&polygon, |[x, _]| right - x);
    }
    if top {
        polygon = behind(&polygon, |[_, y]| y + 0.5);
    }
    if under {
        polygon = behind(&polygon, |[_, y]| bottom - y);
    }
    let polygon: Vec<Corner<[f32; 2]>> = polygon
        .into_iter()
        .map(|(Corner { place: [x, y], values }, made)| {
            // 作った頂点は、切らなかった辺の外へ出ない。
            let place = if made { [x.max(-0.5).min(right), y.max(-0.5).min(bottom)] } else { [x, y] };
            Corner { place: places(snap(place)), values }
        })
        .collect();
    strip(&polygon)
}

/// 凸の多角形 `polygon` を扇に分けた三角形。
///
/// # 契約
/// - 後: 一つ目の頂点と、残りの続く二つずつ @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_strips)
#[flux_rs::spec(fn(&[C]) -> Vec<[C; _]>)]
pub(super) fn fan<C: Copy>(polygon: &[C]) -> Vec<[C; 3]> {
    let Some((hub, rim)) = polygon.split_first() else { return Vec::new() };
    rim.array_windows::<2>().map(|[a, b]| [*hub, *a, *b]).collect()
}

/// 凸の多角形 `polygon` を帯に分けた三角形。
///
/// # 契約
/// - 後: 頂点を 1・2・0・3・(最後) … の順に並べた帯の、続く三つずつ @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_strips)
#[flux_rs::spec(fn(&[C]) -> Vec<[C; _]>)]
pub(super) fn strip<C: Copy>(polygon: &[C]) -> Vec<[C; 3]> {
    // 二つ目から始まる並びの、0 番に続けて前と後ろから交互に取る。
    let turned = polygon.iter().cycle().skip(1).take(polygon.len());
    let mut rest: std::collections::VecDeque<C> = turned.copied().collect();
    let mut order = Vec::with_capacity(polygon.len());
    order.extend(rest.pop_front());
    while let Some(front) = rest.pop_front() {
        order.push(front);
        order.extend(rest.pop_back());
    }
    order.array_windows::<3>().copied().collect()
}
