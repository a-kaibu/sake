//! 三角形を描く先の中へ切る。線は [`super::segment`] が切る。
//!
//! 節: D3D8.CLIP.NDC (変換した頂点は、描く先の端を ±1 とする位置へ直して、外へ出た辺だけを左・右・上・下の順に切る。位置には同次の座標を掛ける)、D3D9.DRAW.XYZ.CLIP (変換する
//! 頂点は切り取りの空間で切る)、D3D8.CLIP.MADE (作った頂点は端の外へ出ない)、D3D8.CLIP.DEPTH (手前と奥は、左右と上下より先に切る)。
//! 切った多角形は扇に分ける。

use super::vertex::{Values, View};

/// 切る多角形の頂点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Corner<P> {
    /// 位置。
    pub(super) place: P,
    /// 補間する値。
    pub(super) values: Values,
    /// 次の頂点への辺が、切る前の三角形の辺か。
    pub(super) edge: bool,
}

/// 多角形の頂点と、切って作ったものかの印。
type Marked = (Corner<[f32; 4]>, bool);

/// 切る辺。
#[derive(Clone, Copy, Debug, PartialEq)]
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
    /// ソフトの据えた面 (D3DRS_CLIPPLANEENABLE) の、切り取りの空間の係数。
    Plane([f32; 4]),
}

/// 横と縦の、変換する頂点を切る順の辺。
pub(super) const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Bottom, Side::Top];
impl Corner<[f32; 4]> {
    /// 横と縦を、同次の座標の内へ戻した頂点。
    ///
    /// # 契約
    /// - 後: 横と縦の大きさは同次の座標を越えない (D3D8.CLIP.MADE) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(super) fn held(self) -> Self {
        let [x, y, z, w] = self.place;
        Corner { place: [x.max(-w).min(w), y.max(-w).min(w), z, w], ..self }
    }
}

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
            Side::Top => w - y,
            Side::Bottom => w + y,
            Side::Near => z,
            Side::Far => w - z,
            Side::Plane([a, b, c, d]) => a * x + b * y + c * z + d * w,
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
/// - 後: 位置と値の [`along`]。次への辺は `a` のもの @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(&Corner<[f32; _]>, &Corner<[f32; _]>, f32) -> Corner<[f32; _]>)]
pub(super) fn between(a: &Corner<[f32; 4]>, b: &Corner<[f32; 4]>, t: f32) -> Corner<[f32; 4]> {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a.place, b.place);
    Corner { place: [along(ax, bx, t), along(ay, by, t), along(az, bz, t), along(aw, bw, t)], values: a.values.joined(&b.values, |a, b| along(a, b, t)), edge: a.edge }
}

/// 大きさ `view` の画面の、画素の中心から半画素の外の端が、切り取りの空間の端に重なるように動かした頂点。
///
/// # 契約
/// - 後: 右と下へ半画素だけ動いた位置 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(Corner<[f32; _]>, &View) -> Corner<[f32; _]>)]
pub(super) fn shifted(Corner { place: [x, y, z, w], values, edge }: Corner<[f32; 4]>, view: &View) -> Corner<[f32; 4]> {
    Corner { place: [x + w / f32::from(view.width), y - w / f32::from(view.height), z, w], values, edge }
}

/// 頂点と辺からの隔たりの並び `polygon` の多角形を、隔たりが負の側で切る。`between` は、頂点から次の頂点への割合の頂点で、最後の引数はそこから外へ出るか。
///
/// # 契約
/// - 後: 隔たりが 0 以上の頂点と、辺をまたぐ所に作った頂点の並び @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[(C, f32)], B) -> Vec<C>)]
fn cut<C: Copy, B: Fn(&C, &C, f32, bool) -> C>(polygon: &[(C, f32)], between: B) -> Vec<C> {
    let mut made = Vec::with_capacity(polygon.len().saturating_add(1));
    for (at, after) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
        let ((corner, here), (next, there)) = (*at, *after);
        if here >= 0.0 {
            made.push(corner);
        }
        if (here >= 0.0) != (there >= 0.0) {
            made.push(between(&corner, &next, here / (here - there), here >= 0.0));
        }
    }
    made
}

/// 三角形 `corners` を、辺 `sides` の順に切った多角形。
///
/// # 契約
/// - 後: 辺の内の部分。印のある頂点と作った頂点の横と縦は、同次の座標の外へ出ない (D3D8.CLIP.MADE) @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn([(Corner<[f32; _]>, bool); _], &[Side]) -> Vec<Corner<[f32; _]>>)]
fn within(corners: [Marked; 3], sides: &[Side]) -> Vec<Corner<[f32; 4]>> {
    let mut polygon = corners.to_vec();
    for side in sides {
        let measured: Vec<(Marked, f32)> = polygon.iter().map(|marked| (*marked, side.beyond(marked.0.place))).collect();
        polygon = cut(&measured, |(a, _), (b, _), t, leaves| {
            let made = between(a, b, t);
            (Corner { edge: made.edge && !leaves, ..made }, true)
        });
    }
    polygon.into_iter().map(|(corner, made)| if made { corner.held() } else { corner }).collect()
}

/// 切り取りの空間の多角形 `corners` の、面 `bounds` の内の多角形。
///
/// # 契約
/// - 後: 初めの多角形のどれかの頂点が外にある面ごとに、最後の頂点から始めて切った多角形。前の面が外の頂点を落としていて切る所が無くても、始まりは一つ戻る (D3D8.CLIP.TURN)。作った頂点の色と反射の色は 8 ビットへ丸める @test(sake::guests d3d8light::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[Corner<[f32; _]>], &[Side]) -> Vec<Corner<[f32; _]>>)]
fn within_bounds(corners: &[Corner<[f32; 4]>], bounds: &[Side]) -> Vec<Corner<[f32; 4]>> {
    let mut polygon = corners.to_vec();
    for side in bounds {
        if corners.iter().any(|corner| side.beyond(corner.place) < 0.0) {
            let last = polygon.pop();
            polygon.splice(0..0, last);
            let measured: Vec<(Corner<[f32; 4]>, f32)> = polygon.iter().map(|corner| (*corner, side.beyond(corner.place))).collect();
            polygon = cut(&measured, |a, b, t, leaves| {
                let made = between(a, b, t);
                Corner { values: made.values.rounded(), edge: made.edge && !leaves, ..made }
            });
        }
    }
    polygon
}

/// 切り取りの空間の三角形 `corners` の、面 `bounds` (手前の面が初め) の内の多角形。
///
/// # 契約
/// - 後: 手前の面で切った多角形を、残りの面で切った多角形 @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8light::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[Corner<[f32; _]>; _], &[Side]) -> Vec<Corner<[f32; _]>>)]
pub(super) fn in_bounds(corners: &[Corner<[f32; 4]>; 3], bounds: &[Side]) -> Vec<Corner<[f32; 4]>> {
    let (near, others) = bounds.split_at(bounds.len().min(1));
    within_bounds(&within_bounds(corners, near), others)
}

/// 切り取りの空間の三角形 `corners` の、大きさ `view` の画面の中の多角形。
///
/// # 契約
/// - 拒む: どの頂点も左右と上下の端の内にあり、切らなければ `None`
/// - 後: 外に頂点のある辺だけを、[`shifted`] の位置で切った多角形。座標を巻く (`wound`) なら元の頂点も同次の座標の外へ出ない @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[Corner<[f32; _]>; _], &View, bool) -> Option<Vec<Corner<[f32; _]>>>)]
pub(super) fn in_space(corners: &[Corner<[f32; 4]>; 3], view: &View, wound: bool) -> Option<Vec<Corner<[f32; 4]>>> {
    let sides: Vec<Side> = SIDES.into_iter().filter(|side| corners.iter().any(|corner| side.beyond(corner.place) < 0.0)).collect();
    (!sides.is_empty()).then(|| within(corners.map(|corner| (shifted(corner, view), wound)), &sides))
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

/// 描く先 `view` の、画面の三角形 `corners` を切った、切り取りの空間の多角形。
///
/// # 契約
/// - 後: 外 (負か、大きさを超える) に頂点のある辺だけを、左、右、上、下の順に、画素の端で切った多角形 (D3D8.CLIP.NDC) @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[Corner<[f32; _]>; _], &View) -> Vec<Corner<[f32; _]>>)]
pub(super) fn on_screen(corners: &[Corner<[f32; 2]>; 3], view: &View) -> Vec<Corner<[f32; 4]>> {
    let [width, height] = [view.width, view.height].map(f32::from);
    let leaves = |side: Side, [x, y]: [f32; 2]| match side {
        Side::Left => x < 0.0,
        Side::Right => x > width,
        Side::Top => y < 0.0,
        Side::Bottom => y > height,
        Side::Near | Side::Far | Side::Plane(_) => false,
    };
    let sides: Vec<Side> = [Side::Left, Side::Right, Side::Top, Side::Bottom].into_iter().filter(|side| corners.iter().any(|corner| leaves(*side, corner.place))).collect();
    let (across, down) = (width / 2.0, height / 2.0);
    let spread = corners.map(|Corner { place: [x, y], values, edge }| {
        let w = 1.0 / values.rhw();
        let (right, below) = ((x - (across - 0.5)) * (1.0 / across), (y - (down - 0.5)) * (1.0 / down));
        Corner { place: [right * w, -(below * w), values.depth() * w, w], values, edge }
    });
    within(spread.map(|corner| (corner, false)), &sides)
}

/// 凸の多角形 `polygon` を扇に分けた三角形。
///
/// # 契約
/// - 後: 一つ目の頂点と、残りの続く二つずつ @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_fans)
#[flux_rs::spec(fn(&[C]) -> Vec<[C; _]>)]
pub(super) fn fan<C: Copy>(polygon: &[C]) -> Vec<[C; 3]> {
    let Some((hub, rim)) = polygon.split_first() else { return Vec::new() };
    rim.array_windows::<2>().map(|[a, b]| [*hub, *a, *b]).collect()
}
