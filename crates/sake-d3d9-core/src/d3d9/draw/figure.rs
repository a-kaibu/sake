//! 図形の並び (D3DPRIMITIVETYPE) と、並びが選ぶ頂点の番号。

use sake_raster::drawing::Corner;
use smallvec::SmallVec;

use super::Refusal;

/// 描く図形の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Figure {
    /// 点 (D3DPT_POINTLIST)。
    Points,
    /// 線。
    Lines(Lines),
    /// 三角形。
    Triangles(Primitive),
}

/// 線を組む図形の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    /// D3DPT_LINELIST。
    List,
    /// D3DPT_LINESTRIP。
    Strip,
}

impl Figure {
    /// D3DPRIMITIVETYPE の語 `kind` の並び。
    ///
    /// # 契約
    /// - 拒む: 7 より大きい語なら [`Refusal::Primitive`]
    /// - 後: 点か線か三角形の並び。使われない 0 と 7 は何も描かない `None` @test(sake::guests d3d9copy::the_default_host_matches_windows) @test(sake::guests d3d9line::the_default_host_matches_windows) @test(sake::guests d3d9dots::the_default_host_matches_windows)
    pub const fn from_word(kind: u32) -> Result<Option<Self>, Refusal> {
        match kind {
            0 | 7 => Ok(None),
            1 => Ok(Some(Figure::Points)),
            2 => Ok(Some(Figure::Lines(Lines::List))),
            3 => Ok(Some(Figure::Lines(Lines::Strip))),
            4 => Ok(Some(Figure::Triangles(Primitive::List))),
            5 => Ok(Some(Figure::Triangles(Primitive::Strip))),
            6 => Ok(Some(Figure::Triangles(Primitive::Fan))),
            _ => Err(Refusal::Primitive),
        }
    }

    /// `count` 個の図形の頂点の数。
    ///
    /// # 契約
    /// - 拒む: 数が 32 ビットに収まらなければ `None`
    /// - 後: 点なら個数、他は並びの [`Lines::vertices`] か [`Primitive::vertices`] @kani(d3d9_vertex_counts)
    #[must_use]
    pub const fn vertices(self, count: u32) -> Option<u32> {
        match self {
            Figure::Points => Some(count),
            Figure::Lines(lines) => lines.vertices(count),
            Figure::Triangles(triangles) => triangles.vertices(count),
        }
    }
}

impl Lines {
    /// `count` 本の線の頂点の数。
    ///
    /// # 契約
    /// - 拒む: 数が 32 ビットに収まらなければ `None`
    /// - 後: 並びなら二つずつ、帯なら一つと一つずつ @kani(d3d9_vertex_counts)
    #[must_use]
    pub const fn vertices(self, count: u32) -> Option<u32> {
        match self {
            Lines::List => count.checked_mul(2),
            Lines::Strip => count.checked_add(1),
        }
    }

    /// `index` 番の線の、頂点の番号。
    ///
    /// # 契約
    /// - 後: 並びは続く二つずつ、帯は一つずつずらした二つ @kani(d3d9_primitive_corners) @test(sake::guests d3d9line::the_default_host_matches_windows)
    #[must_use]
    pub const fn numbers(self, index: usize) -> [usize; 2] {
        match self {
            Lines::List => {
                let first = index.saturating_mul(2);
                [first, first.saturating_add(1)]
            }
            Lines::Strip => [index, index.saturating_add(1)],
        }
    }
}

/// 三角形を組む図形の並び (D3DPRIMITIVETYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primitive {
    /// D3DPT_TRIANGLELIST。
    List,
    /// D3DPT_TRIANGLESTRIP。
    Strip,
    /// D3DPT_TRIANGLEFAN。
    Fan,
}

impl Primitive {
    /// `count` 個の図形の頂点の数。
    ///
    /// # 契約
    /// - 拒む: 数が 32 ビットに収まらなければ `None`
    /// - 後: 並びなら三つずつ、帯と扇なら二つと一つずつ @kani(d3d9_vertex_counts)
    #[must_use]
    pub const fn vertices(self, count: u32) -> Option<u32> {
        match self {
            Primitive::List => count.checked_mul(3),
            Primitive::Strip | Primitive::Fan => count.checked_add(2),
        }
    }

    /// `index` 番の三角形の、頂点の番号。
    ///
    /// # 契約
    /// - 後: 並びは続く三つずつ。帯は一つずつずらした三つで、奇数番は向きが揃うよう初めの二頂点を入れ替える。扇はどれも最初の頂点から始める @kani(d3d9_primitive_corners) @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows)
    #[must_use]
    pub const fn numbers(self, index: usize) -> [usize; 3] {
        let (next, last) = (index.saturating_add(1), index.saturating_add(2));
        match self {
            Primitive::List => {
                let first = index.saturating_mul(3);
                [first, first.saturating_add(1), first.saturating_add(2)]
            }
            Primitive::Strip if index.is_multiple_of(2) => [index, next, last],
            Primitive::Strip => [next, index, last],
            Primitive::Fan => [0, next, last],
        }
    }
}

/// 描く順の図形の頂点の番号。小さな描画では確保しない。
#[derive(Clone, Debug)]
pub(super) enum Shapes {
    /// 点の頂点。
    Points(SmallVec<[[usize; 1]; 4]>),
    /// 線の両端。
    Lines(SmallVec<[[usize; 2]; 4]>),
    /// 三角形の三頂点。
    Triangles(SmallVec<[[usize; 3]; 4]>),
}

impl Shapes {
    /// 同次座標の逆数 `depths` の違う三角形が、画面の上で同じように補間して描けるものだけか確かめる。
    ///
    /// # 契約
    /// - 拒む: 逆数が違い、テクスチャを据えているか、色か二つ目の色が違う三角形があれば [`Refusal::Vertex`]
    /// - 後: 同じ図形 @test(sake::guests d3d9fvf::the_default_host_matches_windows) @test(uneven_depths_are_drawn_only_when_nothing_is_interpolated)
    pub(super) fn flat(self, corners: &[Corner], depths: &[f32], textured: bool) -> Result<Self, Refusal> {
        if let Shapes::Triangles(triangles) = &self {
            for [first, second, third] in triangles {
                let a = at(corners, depths, *first)?;
                let b = at(corners, depths, *second)?;
                let c = at(corners, depths, *third)?;
                let even = a.1 == b.1 && a.1 == c.1;
                let plain = !textured && a.0.color == b.0.color && a.0.color == c.0.color && a.0.glow == b.0.glow && a.0.glow == c.0.glow;
                if !even && !plain {
                    return Err(Refusal::Vertex);
                }
            }
        }
        Ok(self)
    }

    /// 長さ `count` の頂点の番号の並びを `kind` の並びで分けた図形。並びの `index` 番の頂点の番号は `number(index)`。
    ///
    /// # 契約
    /// - 後: 並びの足りる限りの、描く順の図形 @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9copy::the_default_host_matches_windows)
    pub(super) fn new(kind: Figure, count: usize, number: impl Fn(usize) -> Option<usize>) -> Self {
        match kind {
            Figure::Points => Shapes::Points(grouped(count, |index| [index], number)),
            Figure::Lines(kind) => Shapes::Lines(grouped(count, |index| kind.numbers(index), number)),
            Figure::Triangles(kind) => Shapes::Triangles(grouped(count, |index| kind.numbers(index), number)),
        }
    }
}

/// `number` 番の頂点と、その同次座標の逆数。
fn at<'a>(corners: &'a [Corner], depths: &[f32], number: usize) -> Result<(&'a Corner, f32), Refusal> {
    let corner = corners.get(number).ok_or(Refusal::Vertex)?;
    let depth = depths.get(number).ok_or(Refusal::Vertex)?;
    Ok((corner, *depth))
}

/// 図形ごとの並びの番号 `places` を頂点の番号 `number` にしたもの。`count` 個までで、番号の無い図形で終える。
fn grouped<const N: usize>(count: usize, places: impl Fn(usize) -> [usize; N], number: impl Fn(usize) -> Option<usize>) -> SmallVec<[[usize; N]; 4]>
where
    [[usize; N]; 4]: smallvec::Array<Item = [usize; N]>,
{
    let mut made = SmallVec::new();
    for index in 0..count {
        let mut numbers = places(index);
        for at in &mut numbers {
            let Some(found) = number(*at) else { return made };
            *at = found;
        }
        made.push(numbers);
    }
    made
}
