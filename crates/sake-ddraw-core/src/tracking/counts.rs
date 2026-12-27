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

/// IDirect3DDevice::Execute が装置に覚える範囲: これまでに作った頂点を全て囲む箱 (guest/d3d1exec.golden)。SetExecuteData で渡す値は
/// 使わず、ほかの実行バッファで実行しても続く。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Executed {
    /// 作った頂点を囲む箱の左・右・上・下の float のビット。作る前は無い。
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
