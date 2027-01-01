//! 図形を深度の範囲で切る。
//!
//! 画面の座標の頂点は、深度の面を使って描き、CLIPPING (状態 136) が立っているときだけ 0 から 1 で切る (実機: guest/d3d7range.golden)。
//! 投影する前の頂点は、いつも 0 から w で切る。

use sake_num::{Absent, OrAbsent as _};

use super::vertex::Vertex;
use super::clip::Screen;

/// 頂点の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    /// 色。
    pub color: u32,
    /// 鏡面の色 (アルファは霧の係数)。
    pub specular: u32,
}

/// 図形の頂点。画面の座標のものと、投影する前のもの。
pub trait Corner: Copy {
    /// 切り口が描画先の左右の外にあると、描画先の外へも書くか。
    const SPILLS: bool;

    /// 境から内側への距離。
    fn inside(&self, bound: Bound) -> f32;

    /// 境の両側にある二つの頂点を結ぶ辺が、境と交わる所の頂点。
    ///
    /// # 契約
    /// - 後: どの値も両端の間で混ぜた頂点 @test(sake::guests d3d7range::the_default_host_matches_windows) @test(sake::guests d3d7place::the_default_host_matches_windows)
    fn met(bound: Bound, from: &Self, to: &Self) -> Self;

    /// 切るまでもなく描かない図形か。
    ///
    /// # 契約
    /// - 後: 描かないなら真 @test(sake::guests d3d7range::the_default_host_matches_windows)
    fn unseen(corners: &[Self]) -> bool;

    /// 点として描くか。
    ///
    /// # 契約
    /// - 後: 深度の範囲の中なら真。画面の座標の頂点は、描画先の左と上の外なら偽 @test(sake::guests d3d7prims::the_default_host_matches_windows)
    fn shown(&self) -> bool;

    /// 色と鏡面の色 (アルファは霧の係数)。
    fn colors(&self) -> Colors;

    /// 色と鏡面の色を替えた頂点。
    #[must_use]
    fn colored(self, colors: Colors) -> Self;

    /// 画面の座標にした頂点。
    ///
    /// # 契約
    /// - 後: 画面の座標の頂点はそのまま、投影する前の頂点は w で割ってビューポートに写したもの @test(sake::guests d3d7place::the_default_host_matches_windows)
    fn placed(&self, screen: &Screen) -> Option<Vertex>;
}

/// 多角形の頂点と、次の頂点への辺。
#[derive(Clone, Copy)]
pub struct Side<T = Vertex> {
    /// 頂点。
    pub vertex: T,
    /// 次の頂点への辺が元の図形の辺か (切り口の辺は、辺だけの三角形で描かない)。
    pub own: bool,
    /// 描画先の左右の外にあれば、描画先の外へも書く頂点か。
    pub spills: bool,
}

impl<T: Corner> Side<T> {
    /// 元の図形の頂点。
    const fn given(vertex: &T) -> Self {
        Self { vertex: *vertex, own: true, spills: false }
    }

    /// 頂点を画面の座標にする。
    pub fn placed(&self, screen: &Screen) -> Option<Side> {
        Some(Side { vertex: self.vertex.placed(screen)?, own: self.own, spills: self.spills })
    }
}

/// 深度の範囲の、手前か奥の境。
#[derive(Clone, Copy)]
pub enum Bound {
    /// 手前 (深度 0)。
    Near,
    /// 奥 (深度 1)。
    Far,
}

impl Bound {
    /// 境の深度。
    const fn depth(self) -> f32 {
        match self {
            Bound::Near => 0.0,
            Bound::Far => 1.0,
        }
    }
}

/// 二つの色を、チャンネルごとに距離の比で混ぜて切り捨てた色。
///
/// 切り捨てた 4 バイト (実機: guest/d3d7range.golden の -0.5/0.5/0.5 の 7f7f00、guest/d3d7prims.golden の projected)。
#[must_use]
pub(super) fn tinted(start: u32, end: u32, share: f32) -> u32 {
    let mut bytes = start.to_le_bytes();
    for (byte, end) in bytes.iter_mut().zip(end.to_le_bytes()) {
        *byte = super::float::byte(mixed(f32::from(*byte), f32::from(end), share));
    }
    u32::from_le_bytes(bytes)
}

/// 二つの値を距離の比で混ぜる。
#[must_use]
pub fn mixed(start: f32, end: f32, share: f32) -> f32 {
    (end - start) * share + start
}

/// 境と交わる所までの、辺の長さの比。
pub fn share<T: Corner>(bound: Bound, from: &T, to: &T) -> f32 {
    let (near, far) = (from.inside(bound), to.inside(bound));
    near / (near - far)
}

impl Corner for Vertex {
    // 実機は、切り口が描画先の左右の外にある三角形を端で止めず、隣の行のメモリへも書く (sake-ddraw の probe19 の d3d7range)。
    const SPILLS: bool = true;

    fn inside(&self, bound: Bound) -> f32 {
        match bound {
            Bound::Near => self.z,
            Bound::Far => 1.0 - self.z,
        }
    }

    fn met(bound: Bound, from: &Self, to: &Self) -> Self {
        let share = share(bound, from, to);
        let mix = |start: f32, end: f32| mixed(start, end, share);
        let ([x0, y0], [x1, y1]) = (from.at, to.at);
        let ([u0, v0], [u1, v1]) = (from.texture, to.texture);
        Self { at: [mix(x0, x1), mix(y0, y1)], z: bound.depth(), rhw: mix(from.rhw, to.rhw), color: tinted(from.color, to.color, share), specular: tinted(from.specular, to.specular, share), texture: [mix(u0, u1), mix(v0, v1)] }
    }

    // 実機は、どの頂点も手前か、どの頂点も奥の境の上か外の図形を描かない (guest/d3d7range.golden の on の 1・1/1/1.5)。
    fn unseen(corners: &[Self]) -> bool {
        corners.iter().all(|vertex| vertex.z >= 1.0) || corners.iter().all(|vertex| vertex.z < 0.0)
    }

    // 点は、描画先の左と上の外でも描かない (guest/d3d7prims.golden の points 10)。
    fn shown(&self) -> bool {
        let [x, y] = self.at;
        !Self::unseen(&[*self]) && x >= 0.0 && y >= 0.0
    }

    fn colors(&self) -> Colors {
        Colors { color: self.color, specular: self.specular }
    }

    fn colored(self, Colors { color, specular }: Colors) -> Self {
        Self { color, specular, ..self }
    }

    fn placed(&self, _screen: &Screen) -> Option<Vertex> {
        Some(*self)
    }
}

/// 平たんな陰影の図形の頂点。色と鏡面の色を第一の頂点のものにし、霧の係数 (鏡面の色のアルファ) は頂点ごとに残す。
pub fn shaded<T: Corner, const N: usize>(corners: [T; N], smooth: bool) -> [T; N] {
    let Some(Colors { color, specular: first }) = corners.first().map(Corner::colors).filter(|_| !smooth) else { return corners };
    corners.map(|vertex| {
        let own = vertex.colors().specular;
        vertex.colored(Colors { color, specular: (first & 0x00ff_ffff) | (own & 0xff00_0000) })
    })
}

/// 線分を深度の範囲で切る。
pub fn cut_line<T: Corner>(tips: [T; 2]) -> Option<[T; 2]> {
    if T::unseen(&tips) {
        return None;
    }
    let [mut from, mut to] = tips;
    for bound in [Bound::Near, Bound::Far] {
        match (from.inside(bound) < 0.0, to.inside(bound) < 0.0) {
            (true, true) => return None,
            (true, false) => from = T::met(bound, &from, &to),
            (false, true) => to = T::met(bound, &from, &to),
            (false, false) => {}
        }
    }
    Some([from, to])
}

/// 切らない三角形の辺の列。第三の頂点が、広がりの中心である。
pub const fn whole_triangle<T: Corner>([first, second, third]: &[T; 3]) -> [Side<T>; 3] {
    [Side::given(third), Side::given(first), Side::given(second)]
}

/// 三角形を深度の範囲で切る。
pub fn cut_triangle<T: Corner>(corners: &[T; 3]) -> Option<Vec<Side<T>>> {
    if T::unseen(corners) {
        return Some(Vec::new());
    }
    let mut sides: Option<Vec<Side<T>>> = None;
    for bound in [Bound::Near, Bound::Far] {
        let out = |side: &Side<T>| side.vertex.inside(bound) < 0.0;
        let own = corners.each_ref().map(Side::given);
        let before = sides.as_deref().absent(Absent::Omitted, &own);
        if before.iter().any(out) {
            sides = Some(kept(before, bound));
        }
    }
    sides
}

/// 多角形の、一つの境の内側。
///
/// 内側の頂点と、辺が境と交わる所の頂点を、最後の頂点から元の回りに並べた列 (実機: guest/d3d7range.golden の on32 solid -0.5/1.5/0.5)。
fn kept<T: Corner>(sides: &[Side<T>], bound: Bound) -> Vec<Side<T>> {
    let mut found = Vec::new();
    let from = sides.iter().cycle().skip(sides.len().saturating_sub(1));
    for (side, next) in from.zip(sides) {
        let (stays, comes) = (side.vertex.inside(bound) >= 0.0, next.vertex.inside(bound) >= 0.0);
        if stays {
            found.push(*side);
        }
        if stays != comes {
            // 出る所の頂点からは切り口の辺、入る所の頂点からは元の辺が続く。
            found.push(Side { vertex: T::met(bound, &side.vertex, &next.vertex), own: comes && side.own, spills: T::SPILLS });
        }
    }
    found
}
