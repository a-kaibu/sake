//! Direct3D 5・6 の装置が描くたびに書き換える、クリップの状態と統計 (guest/d3d6count.golden)。
//!
//! クリップの状態の語は、下位が「どれかの頂点が外」、12 ビット上が「どの頂点も外」の外側の符号。範囲は描いた頂点を囲む箱で、
//! 変換の要る頂点の箱は前の範囲と合わせてから一画素ずつ広げてビューポートに収め、手前と奥で切った点はそのまま足す。画面座標の頂点は置いた位置のままで収めない。

use sake_raster::soft3d::clip::{ClipVertex, Screen, small_f32};
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_raster::soft3d::float::truncate;
use sake_save::Save;

/// ビューポートの左の外。
const LEFT: u32 = 1;
/// 右の外。
const RIGHT: u32 = 2;
/// 上の外。
const TOP: u32 = 4;
/// 下の外。
const BOTTOM: u32 = 8;
/// 手前の外。
const FRONT: u32 = 0x10;
/// 奥の外。
const BACK: u32 = 0x20;
/// 「どの頂点も外」の符号の置き場。
const INTERSECTION: u32 = 0x00ff_f000;
/// 何も描いていない箱の左と上の端。
const FAR_AWAY: f32 = 2048.0;

/// クリップの状態: D3DCLIPSTATUS の dwStatus と、範囲の左・右・上・下の端の float のビット。
pub type Status = (u32, [u32; 4]);

/// 画面の上の箱。
#[derive(Clone, Copy)]
struct Reach {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

impl Reach {
    const fn empty() -> Self {
        Self { left: FAR_AWAY, right: 0.0, top: FAR_AWAY, bottom: 0.0 }
    }

    /// どの点を足しても、その点になる箱。
    const fn empty_anywhere() -> Self {
        Self { left: f32::INFINITY, right: f32::NEG_INFINITY, top: f32::INFINITY, bottom: f32::NEG_INFINITY }
    }

    const fn add(&mut self, [x, y]: [f32; 2]) {
        self.left = self.left.min(x);
        self.right = self.right.max(x);
        self.top = self.top.min(y);
        self.bottom = self.bottom.max(y);
    }

    /// ビューポート `view` の中に収める。何も入っていない箱は、空のまま端へ寄る。
    const fn within(self, view: Self) -> Self {
        Self { left: self.left.max(view.left), right: self.right.min(view.right), top: self.top.max(view.top), bottom: self.bottom.min(view.bottom) }
    }

    const fn grown(self) -> Self {
        Self { left: self.left - 1.0, right: self.right + 1.0, top: self.top - 1.0, bottom: self.bottom + 1.0 }
    }

    const fn joined(self, other: Self) -> Self {
        Self { left: self.left.min(other.left), right: self.right.max(other.right), top: self.top.min(other.top), bottom: self.bottom.max(other.bottom) }
    }

    const fn of(bits: [u32; 4]) -> Self {
        let [left, right, top, bottom] = bits;
        Self { left: f32::from_bits(left), right: f32::from_bits(right), top: f32::from_bits(top), bottom: f32::from_bits(bottom) }
    }

    const fn bits(self) -> [u32; 4] {
        [self.left.to_bits(), self.right.to_bits(), self.top.to_bits(), self.bottom.to_bits()]
    }
}

/// ビューポート (左・上・幅・高さ) の箱。
fn view_of(area: [u32; 4]) -> Reach {
    let [x, y, width, height] = area.map(small_f32);
    Reach { left: x, right: x + width, top: y, bottom: y + height }
}

/// 画面座標の点の外側の符号。右と下の端の上は外 (guest/d3d6count.golden の edge)。
fn screen_codes([x, y]: [f32; 2], view: Reach) -> u32 {
    let mut codes = 0;
    if x < view.left {
        codes |= LEFT;
    }
    if x >= view.right {
        codes |= RIGHT;
    }
    if y < view.top {
        codes |= TOP;
    }
    if y >= view.bottom {
        codes |= BOTTOM;
    }
    codes
}

/// 切り取る座標 (0 から w がビューポートの中) の点の外側の符号。境の上は中。
fn clip_codes(at: &ClipVertex) -> u32 {
    codes_of([at.x, at.y, at.z, at.w])
}

/// 切り取る座標の点 (x, y, z, w) の外側の符号 (D3DCLIP の左 1・右 2・上 4・下 8・手前 16・奥 32)。
#[must_use]
pub fn codes_of([x, y, z, w]: [f32; 4]) -> u32 {
    let mut codes = 0;
    if x < 0.0 {
        codes |= LEFT;
    }
    if x > w {
        codes |= RIGHT;
    }
    if y > w {
        codes |= TOP;
    }
    if y < 0.0 {
        codes |= BOTTOM;
    }
    if z < 0.0 {
        codes |= FRONT;
    }
    if z > w {
        codes |= BACK;
    }
    codes
}

/// 描いた頂点の外側の符号を状態の語に足す。
fn noted(word: u32, codes: &[u32]) -> u32 {
    let Some((first, rest)) = codes.split_first() else { return word };
    let (any, all) = rest.iter().fold((*first, *first), |(any, all), code| (any | code, all & code));
    (word & !INTERSECTION) | (word & (all << 12) & INTERSECTION) | any
}

/// 描いた後に書き換えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tracked {
    /// 符号。
    pub codes: bool,
    /// 範囲。
    pub extents: bool,
}

/// 画面座標の頂点を描いた後の状態。
#[must_use]
pub fn after_screen(status: Status, points: &[[f32; 2]], area: [u32; 4], Tracked { codes, extents }: Tracked) -> Status {
    let (mut word, mut bits) = status;
    if points.is_empty() {
        return status;
    }
    let view = view_of(area);
    if codes {
        word = noted(word, &points.iter().map(|at| screen_codes(*at, view)).collect::<Vec<_>>());
    }
    if extents {
        let mut reach = Reach::of(bits);
        for at in points {
            reach.add(*at);
        }
        bits = reach.bits();
    }
    (word, bits)
}

/// 切り取る面。
#[derive(Clone, Copy)]
enum Plane {
    Near,
    Far,
}

impl Plane {
    /// 面の内側を正にした距離。
    const fn inside(self, at: &ClipVertex) -> f32 {
        match self {
            Self::Near => at.z,
            Self::Far => at.w - at.z,
        }
    }
}

/// 切った図形の角。`made` は切ってできた点。
#[derive(Clone, Copy)]
struct Corner {
    at: ClipVertex,
    made: bool,
}

/// 二つの角の間の、面の上の点。
fn met(plane: Plane, from: Corner, to: Corner) -> Corner {
    let (a, b) = (plane.inside(&from.at), plane.inside(&to.at));
    let share = a / (a - b);
    let mix = |start: f32, end: f32| start + (end - start) * share;
    let at = ClipVertex { x: mix(from.at.x, to.at.x), y: mix(from.at.y, to.at.y), z: mix(from.at.z, to.at.z), w: mix(from.at.w, to.at.w), ..from.at };
    Corner { at, made: true }
}

/// 図形を面で切る。`closed` でない線分は、端から端への辺が一本。
fn cut(plane: Plane, shape: &[Corner], closed: bool) -> Vec<Corner> {
    let mut kept = Vec::new();
    let edges = if closed { shape.len() } else { shape.len().saturating_sub(1) };
    for (index, from) in shape.iter().enumerate() {
        let inside = plane.inside(&from.at) >= 0.0;
        if inside {
            kept.push(*from);
        }
        if index < edges
            && let Some(to) = shape.get(index.saturating_add(1)).or_else(|| shape.first())
            && inside != (plane.inside(&to.at) >= 0.0)
        {
            kept.push(met(plane, *from, *to));
        }
    }
    kept
}

/// 画面の上の位置。w が 0 の点は置けない。
fn placed(at: &ClipVertex, screen: Screen) -> Option<[f32; 2]> {
    (at.w != 0.0).then(|| screen.placed([at.x, at.y], 1.0 / at.w))
}

/// 変換の要る頂点の図形を描いた後の状態。`figures` はそれぞれ点・線分・三角形の頂点。
#[must_use]
pub fn after_projected(status: Status, (figures, loose): (&[&[ClipVertex]], &[ClipVertex]), (screen, area): (Screen, [u32; 4]), extents: bool) -> Status {
    let (mut word, mut bits) = status;
    if figures.is_empty() && loose.is_empty() {
        return status;
    }
    // 変換の要る頂点は、DONOTCLIP でも符号を取る (guest/d3d6count.golden の unclipped)。
    word = noted(word, &figures.iter().flat_map(|figure| figure.iter()).chain(loose).map(clip_codes).collect::<Vec<_>>());
    if extents {
        let (mut own, mut made) = (Reach::empty(), Reach::empty());
        for figure in figures {
            // 一つの面の外に丸ごとある図形は、何も足さない。
            if figure.iter().map(clip_codes).fold(!0, |all, code| all & code) != 0 {
                continue;
            }
            let mut shape: Vec<Corner> = figure.iter().map(|at| Corner { at: *at, made: false }).collect();
            for plane in [Plane::Near, Plane::Far] {
                shape = cut(plane, &shape, figure.len() > 2);
            }
            for corner in shape {
                if let Some(at) = placed(&corner.at, screen) {
                    if corner.made { &mut made } else { &mut own }.add(at);
                }
            }
        }
        for at in loose.iter().filter(|at| at.z >= 0.0 && at.z <= at.w) {
            if let Some(at) = placed(at, screen) {
                own.add(at);
            }
        }
        let view = view_of(area);
        // 一画素の広げは、前の範囲と合わせた後に掛かる。同じ図形を重ねて描くと範囲は一度ずつ広がる (guest/d3d6vb.golden の again)。
        let mut reach = Reach::of(bits).joined(own).grown().within(view);
        if made.left <= made.right {
            reach = reach.joined(made.within(view));
        }
        bits = reach.bits();
    }
    (word, bits)
}

/// IDirect3DDevice2 の D3DSTATS が数えるもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Counts {
    /// 三角形の数。
    #[save(1)]
    pub triangles: u32,
    /// 線分の数。
    #[save(2)]
    pub lines: u32,
    /// 点の数。
    #[save(3)]
    pub points: u32,
    /// 渡した頂点の数。
    #[save(4)]
    pub vertices: u32,
}

impl Counts {
    /// 渡した頂点を `vertices` 個足す。
    ///
    /// # 契約
    /// - 後: 頂点の数だけが、32 ビットで回って増える @test(sake_ddraw_core::tracking::tests::submitted_vertices_are_counted)
    pub const fn submit(&mut self, vertices: u32) {
        self.vertices = self.vertices.wrapping_add(vertices);
    }
}

/// 一度に描いた図形の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// 三角形の数。
    pub triangles: u32,
    /// 線分の数。
    pub lines: u32,
    /// 点の数。
    pub points: u32,
}

/// D3DSTATS の大きさ。
pub const STATS_BYTES: u32 = 24;

impl Counts {
    /// 描いた図形の数を足す。数は 32 ビットで一周する。
    pub const fn add(&mut self, Drawn { triangles, lines, points }: Drawn) {
        self.triangles = self.triangles.wrapping_add(triangles);
        self.lines = self.lines.wrapping_add(lines);
        self.points = self.points.wrapping_add(points);
    }

    /// D3DSTATS の語: 大きさ、三角形、線分、点、スパン、頂点 (guest/d3d6count.golden)。
    #[must_use]
    pub const fn words(self) -> [u32; 6] {
        [STATS_BYTES, self.triangles, self.lines, self.points, 0, self.vertices]
    }
}

/// 作った頂点の画面の座標 `made` (f32 のビット) が、全てビューポートの範囲 `area` (左・上・幅・高さ) の中か。
///
/// # 契約
/// - 後: 外の点 (NaN も) が一つも無ければ真 @test(sake_ddraw_core::tracking::tests::a_viewport_holds_only_its_points)
#[must_use]
pub fn holds(area: [u32; 4], made: &[[u32; 2]]) -> bool {
    let [x, y, width, height] = area;
    let (left, top, right, bottom) = (small_f32(x), small_f32(y), small_f32(x.saturating_add(width)), small_f32(y.saturating_add(height)));
    made.iter().all(|at| {
        let [px, py] = at.map(f32::from_bits);
        px >= left && py >= top && px <= right && py <= bottom
    })
}
#[cfg(test)]
mod tests;

/// IDirect3DDevice::Execute が装置に覚える範囲: これまでに作った頂点を全て囲む箱 (guest/d3d1exec.golden)。SetExecuteData で渡す値は
/// 使わず、ほかの実行バッファで実行しても続く。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Executed {
    /// 作った頂点を囲む箱の左・右・上・下の float のビット。作る前は無い。
    #[save(1)]
    raw: Option<[u32; 4]>,
}

impl Executed {
    /// 作った頂点の位置 `made` (x, y の float のビット) を足す。
    pub fn add(&mut self, made: &[[u32; 2]]) {
        if made.is_empty() {
            return;
        }
        let mut reach = match self.raw {
            Some(bits) => Reach::of(bits),
            None => Reach::empty_anywhere(),
        };
        for at in made {
            reach.add(at.map(f32::from_bits));
        }
        self.raw = Some(reach.bits());
    }

    /// dsStatus.drExtent の左・上・右・下: 箱を一画素ずつ広げてビューポート `area` に収め、近い整数にする (半分は上)。
    #[must_use]
    pub fn rect(self, area: [u32; 4]) -> [u32; 4] {
        let Some(bits) = self.raw else { return [0; 4] };
        let bounded = Reach::of(bits).grown().within(view_of(area));
        [bounded.left, bounded.top, bounded.right, bounded.bottom].map(|edge| truncate(edge + 0.5).map(u32::clamped).absent(Absent::OutOfRange, 0))
    }
}
