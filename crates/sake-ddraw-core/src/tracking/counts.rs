//! 描いた数の勘定と、描いた点が表示の範囲に収まるかの判定。

use super::*;

/// IDirect3DDevice2 の D3DSTATS が数えるもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Counts {
    /// 三角形の数。
    pub triangles: u32,
    /// 線分の数。
    pub lines: u32,
    /// 点の数。
    pub points: u32,
    /// 渡した頂点の数。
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

/// IDirect3DDevice::Execute が装置に覚える範囲と状態の語。範囲は、写した頂点を囲む箱と、変換した頂点を一画素広げて囲む箱を合わせた
/// もので、SETSTATUS が置き直す。SetExecuteData で渡す値は使わず、ほかの実行バッファで実行しても続く (guest/d3d1exec.golden・
/// guest/d3d1xf.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Executed {
    /// 箱の左・右・上・下の float のビット。何も入れる前は無い。
    raw: Option<[u32; 4]>,
    /// dsStatus.dwStatus。
    pub status: u32,
}

impl Default for Executed {
    fn default() -> Self {
        Self { raw: None, status: ZNOTVISIBLE }
    }
}

/// D3DSTATUS_ZNOTVISIBLE。装置を作ったときの dwStatus。
const ZNOTVISIBLE: u32 = 0x0100_0000;

impl Executed {
    const fn reach(self) -> Reach {
        match self.raw {
            Some(bits) => Reach::of(bits),
            None => Reach::empty_anywhere(),
        }
    }

    /// 写した頂点の位置 `made` (x, y の float のビット) を足す。
    pub fn add(&mut self, made: &[[u32; 2]]) {
        if made.is_empty() {
            return;
        }
        let mut reach = self.reach();
        for at in made {
            reach.add(at.map(f32::from_bits));
        }
        self.raw = Some(reach.bits());
    }

    /// 変換した頂点を作る: 今の箱を一画素広げ、ビューポートの中に作った頂点 `made` の箱を一画素広げて合わせる。
    pub fn transformed(&mut self, made: &[[u32; 2]]) {
        let mut own = Reach::empty_anywhere();
        for at in made {
            own.add(at.map(f32::from_bits));
        }
        if self.raw.is_none() && made.is_empty() {
            return;
        }
        self.raw = Some(self.reach().grown().joined(own.grown()).bits());
    }

    /// SETSTATUS の範囲 `extent` (x1・y1・x2・y2) に置き直す。
    pub fn set(&mut self, extent: [i32; 4]) {
        let [left, top, right, bottom] = extent.map(|edge| small_f32(edge.cast_unsigned()));
        self.raw = Some(Reach { left, right, top, bottom }.bits());
    }

    /// dsStatus.drExtent の左・上・右・下: 箱を一画素ずつ広げてビューポート `area` に収め、近い整数にする (半分は上)。
    #[must_use]
    pub fn rect(self, area: [u32; 4]) -> [u32; 4] {
        let Some(bits) = self.raw else { return [0; 4] };
        let bounded = Reach::of(bits).grown().within(view_of(area));
        [bounded.left, bounded.top, bounded.right, bounded.bottom].map(|edge| truncate(edge + 0.5).map(u32::clamped).absent(Absent::OutOfRange, 0))
    }
}
