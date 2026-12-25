//! 三角形・線・点を面へ描く (Direct3D 7 までのソフトウェアの装置)。
//!
//! 塗る画素と頂点から混ざる値は [`super::triangle`]・[`super::line`]・[`super::planes`] が決める。ここは画素の経路 (テクスチャ・鏡面・霧・深度・ブレンド) を通して面へ書く。

use crate::surface::plane::{Plane, Rect};

use super::Beyond;
use super::float::deepened;
use super::line::{self, Cut, Tip, pixel_of};
use super::near::Scale;
use super::output::{self, AlphaTest, Blend, Depth};
use super::planes::{Dot, Dots, Given, Span, Values};
use super::range::Side;
use super::stage::{self, Texture};
use super::triangle::{Corner, Extent, Walk};
use super::vertex::Vertex;

/// 霧の表 (D3DRS_FOGTABLEMODE)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FogTable {
    /// 表を使わず、鏡面の色のアルファの 256 倍。
    Vertex,
    /// exp(-density·z)。
    Exponential {
        /// 濃さ。
        density: f32,
    },
    /// exp(-(density·z)²)。
    Squared {
        /// 濃さ。
        density: f32,
    },
    /// (end - z) / (end - start)。
    Linear {
        /// 始め。
        start: f32,
        /// 終わり。
        end: f32,
    },
    /// 列挙の外の表は、元の色のまま。
    Clear,
}

/// 霧。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    /// 係数の出し方。
    pub table: FogTable,
    /// 霧の色 (D3DCOLOR)。
    pub color: u32,
}

/// 渡された色のチャンネルの混ぜ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shading {
    /// 16 ビットの描画先でディザを掛けるか。
    pub dither: bool,
    /// 鏡面の色を足すか。
    pub specular: bool,
}

/// 三角形の塗り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// 三つの頂点。
    Points,
    /// 三つの辺。
    Edges,
    /// 中。
    Solid,
}

/// 画素の経路の設定 — テクスチャとブレンドと深度とフォグの束 (引数の数を抑える)。
pub struct Pipe<'a> {
    /// テクスチャ (段 0)。
    pub texture: Option<&'a Texture<'a>>,
    /// 描画先との混ぜ。
    pub blend: Option<Blend>,
    /// アルファテスト。
    pub alpha_test: Option<AlphaTest>,
    /// 深度のテスト。
    pub depth: Option<&'a mut Depth<'a>>,
    /// 霧。
    pub fog: Option<Fog>,
}

/// 頂点の霧の係数。65535 が元の色のまま、0 が霧の色。
///
/// 表の霧も、画素の z でなく頂点の z から係数を出し、三角形の中で混ぜる (実機: d3d7fog.golden の tes-0-1)。表があれば値を 0 から 1 に収めた 65535 倍
/// (実機: guest/d3d7slope.golden の fog/exp など)。
fn fog_factor(fog: Option<Fog>, vertex: &Vertex) -> f32 {
    let z = vertex.z;
    let factor = match fog.map(|fog| fog.table) {
        None | Some(FogTable::Vertex) => {
            let [.., alpha] = vertex.specular.to_le_bytes();
            return f32::from(alpha) * 256.0;
        }
        Some(FogTable::Exponential { density }) => libm::expf(-density * z),
        Some(FogTable::Squared { density }) => libm::expf(-(density * z) * (density * z)),
        Some(FogTable::Linear { start, end }) if end != start => (end - z) / (end - start),
        Some(FogTable::Linear { .. } | FogTable::Clear) => 1.0,
    };
    factor.clamp(0.0, 1.0) * 65535.0
}

/// 三角形ひとつを画素の経路 (色・テクスチャ・ブレンド・深度) で面へ描く。
///
/// 座標か傾きが実機の 32 ビットの整数に入らなければ `Beyond`。
fn rasterize(bytes: &mut [u8], plane: Plane, (sides, shading): ([&Side; 3], Shading), view: Rect, pipe: &mut Pipe<'_>) -> Result<(), Beyond> {
    let scale = Scale::new(nearest_of(sides.map(|side| &side.vertex)));
    let corners = sides.map(|side| {
        let [x, y] = side.vertex.at;
        Corner { x, y, values: valued(&side.vertex, pipe.fog, scale) }
    });
    let extent = Extent { width: i64::from(plane.width()), height: i64::from(plane.height()) };
    let Some(mut walk) = Walk::new(corners, extent)? else { return Ok(()) };
    // 端で切らない三角形の帯は、面の右の端を越えて、行の余りと次の行の始めへ続く (kikizake D3D7.TRI.WALK)。
    let view = if walk.runs_on() && i64::from(view.right) == extent.width { Rect { right: i32::MAX, ..view } } else { view };
    while let Some(span) = walk.span()? {
        band(bytes, plane, shading, view, pipe, span)?;
    }
    Ok(())
}

/// 図形の頂点の、一番大きい rhw。
fn nearest_of<const N: usize>(vertices: [&Vertex; N]) -> f32 {
    let mut most = 0.0f32;
    for vertex in vertices {
        most = most.max(vertex.rhw);
    }
    most
}

/// 頂点の、混ぜる値。深度は [`deepened`] の値。
fn valued(vertex: &Vertex, fog: Option<Fog>, scale: Scale) -> Values {
    let [blue, green, red, _] = vertex.specular.to_le_bytes();
    Values::new(Given { color: vertex.color.to_le_bytes(), specular: [blue, green, red], fog: fog_factor(fog, vertex), depth: deepened(vertex.z), rhw: vertex.rhw, scale, texture: vertex.texture })
}

/// 帯の画素のうち `view` の中のものを、画素の経路に通す。
fn band(bytes: &mut [u8], plane: Plane, shading: Shading, view: Rect, pipe: &mut Pipe<'_>, span: Span) -> Result<(), Beyond> {
    let mut dots = Dots::new(span, pipe.texture.is_some())?;
    while let Some(next) = dots.dot()? {
        spot(bytes, plane, shading, view, pipe, &next);
    }
    Ok(())
}

/// `view` の中の画素を画素の経路に通す。
fn spot(bytes: &mut [u8], plane: Plane, shading: Shading, view: Rect, pipe: &mut Pipe<'_>, next: &Dot) {
    let (Ok(x), Ok(y)) = (u32::try_from(next.x), u32::try_from(next.y)) else { return };
    if !inside(view, x, y) {
        return;
    }
    let Some((raw, deep)) = dot(bytes, plane, shading, pipe, [x, y], next) else { return };
    // 読めた画素なので、書く所も面の中にある。
    let _: Option<()> = plane.put_beyond_right(bytes, [x, y], raw);
    if let Some(value) = deep
        && let Some(depth) = &mut pipe.depth
    {
        let _: Option<()> = depth.plane.put_beyond_right(depth.bytes, [x, y], value);
    }
}

/// 線を画素の経路で面へ描く。
/// # Errors
///
/// 座標か傾きが実機の 32 ビットの整数に入らなければ [`Beyond`]。
pub fn rasterize_line(bytes: &mut [u8], plane: Plane, (ends, shading): ([Vertex; 2], Shading), view: Rect, pipe: &mut Pipe<'_>, last: bool) -> Result<(), Beyond> {
    if beside(&ends.map(|vertex| vertex.at), view) {
        return Ok(());
    }
    let scale = Scale::thin(nearest_of(ends.each_ref()));
    let tips = ends.map(|vertex| Tip { at: vertex.at, values: valued(&vertex, pipe.fog, scale) });
    stroke(bytes, plane, shading, view, pipe, (tips, Cut::Line, last))
}

/// 点を画素の経路で面へ描く。
/// # Errors
///
/// 座標か傾きが実機の 32 ビットの整数に入らなければ [`Beyond`]。
pub fn rasterize_point(bytes: &mut [u8], plane: Plane, (vertex, shading): (&Vertex, Shading), view: Rect, pipe: &mut Pipe<'_>) -> Result<(), Beyond> {
    let [x, y] = pixel_of(vertex.at)?;
    band(bytes, plane, shading, view, pipe, Span { x, y, length: 1, back: false, start: valued(vertex, pipe.fog, Scale::thin(vertex.rhw)), change: Values::ZERO })
}

/// 多角形を、最初の頂点から広がる三角形 (続く二つの頂点と最初の頂点) に分けて、中か辺か頂点を画素の経路で面へ描く。
/// # Errors
///
/// 座標か傾きが実機の 32 ビットの整数に入らなければ [`Beyond`]。
pub fn rasterize_polygon(bytes: &mut [u8], plane: Plane, (sides, shading): (&[Side], Shading), view: Rect, pipe: &mut Pipe<'_>, (fill, last): (Fill, bool)) -> Result<(), Beyond> {
    let fog = pipe.fog;
    let tip = |vertex: &Vertex, scale: Scale| Tip { at: vertex.at, values: valued(vertex, fog, scale) };
    let Some((hub, rest)) = sides.split_first() else { return Ok(()) };
    if fill == Fill::Points {
        // 列の始めは三角形の第三の頂点なので、渡した順では最後に来る (kikizake の zeroarea-7-*-1)。
        for Side { vertex, .. } in rest.iter().chain([hub]) {
            rasterize_point(bytes, plane, (vertex, shading), view, pipe)?;
        }
        return Ok(());
    }
    if fill == Fill::Edges && sides.iter().any(|side| !line::near(side.vertex.at)) {
        let places: Vec<[f32; 2]> = sides.iter().map(|side| side.vertex.at).collect();
        if beside(&places, view) {
            return Ok(());
        }
    }
    let reach = f64::from(plane.width());
    let astray = |side: &Side| side.spills && !(0.0..=reach).contains(&f64::from(side.vertex.at[0]));
    if fill == Fill::Solid && sides.iter().any(astray) {
        return Err(Beyond);
    }
    let closing = rest.len().saturating_sub(2);
    for (index, pair) in rest.windows(2).enumerate() {
        let [from, to] = pair else { return Ok(()) };
        if fill == Fill::Solid {
            rasterize(bytes, plane, ([from, to, hub], shading), view, pipe)?;
            continue;
        }
        for (start, end, drawn) in [(from, to, from.own), (to, hub, to.own && index == closing), (hub, from, hub.own && index == 0)] {
            if drawn {
                let scale = Scale::thin(nearest_of([&start.vertex, &end.vertex]));
                stroke(bytes, plane, shading, view, pipe, ([tip(&start.vertex, scale), tip(&end.vertex, scale)], Cut::Edge, last))?;
            }
        }
    }
    Ok(())
}

/// 線の歩みの画素を書く。
fn stroke(bytes: &mut [u8], plane: Plane, shading: Shading, view: Rect, pipe: &mut Pipe<'_>, (tips, cut, last): ([Tip; 2], Cut, bool)) -> Result<(), Beyond> {
    let Some(mut walk) = line::Walk::new(tips, view, cut, last)? else { return Ok(()) };
    while let Some(next) = walk.pixel() {
        band(bytes, plane, shading, view, pipe, next)?;
    }
    Ok(())
}

/// 全ての頂点が矩形の同じ側の外にあるか。
fn beside(places: &[[f32; 2]], view: Rect) -> bool {
    let edge = |at: i32| f64::from(at);
    let [mut left, mut top, mut right, mut bottom] = [true; 4];
    for at in places {
        let [x, y] = at.map(f64::from);
        left &= x < edge(view.left);
        top &= y < edge(view.top);
        right &= x >= edge(view.right);
        bottom &= y >= edge(view.bottom);
    }
    left || top || right || bottom
}

/// 画素が矩形の中か。
fn inside(rect: Rect, x: u32, y: u32) -> bool {
    let (x, y) = (i64::from(x), i64::from(y));
    x >= i64::from(rect.left) && x < i64::from(rect.right) && y >= i64::from(rect.top) && y < i64::from(rect.bottom)
}

/// 画素を一つ、画素の経路に通した結果。
fn dot(bytes: &[u8], plane: Plane, shading: Shading, pipe: &Pipe<'_>, at: [u32; 2], next: &Dot) -> Option<(u32, Option<u32>)> {
    let old = plane.beyond_right(bytes, at)?;
    let [mut blue, mut green, mut red, mut alpha] = next.words;
    if let Some(texture) = pipe.texture {
        let high = |word: u16| u32::from(word >> 8);
        let [r, g, b, a] = stage::sample(texture, next.texture)?;
        // 画素のアルファは ALPHAOP で作る (実機: d3d7tex32.golden)。
        let [mixed_red, mixed_green, mixed_blue] = stage::combine(texture, [high(red), high(green), high(blue)], [r, g, b]);
        [blue, green, red, alpha] = [word_of(mixed_blue)?, word_of(mixed_green)?, word_of(mixed_red)?, word_of(stage::alpha_out(texture, high(alpha), a))?];
    }
    if pipe.alpha_test.is_some_and(|test| !test.passes(alpha)) {
        return None;
    }
    let deep = match pipe.depth.as_deref() {
        Some(depth) => {
            let stored = depth.plane.beyond_right(depth.bytes, at)?;
            let value = depth.format.stored(next.depth, stored);
            if !depth.compare.holds(value, stored) {
                return None;
            }
            depth.write.then_some(value)
        }
        None => None,
    };
    if shading.specular {
        let [low, middle, high] = next.specular;
        (blue, green, red) = (blue.saturating_add(low), green.saturating_add(middle), red.saturating_add(high));
    }
    if let Some(fog) = pipe.fog {
        let [low, middle, high, _] = fog.color.to_le_bytes();
        let mixed = |word: u16, fog: u8| {
            let [_, value] = word.to_le_bytes();
            u16::from(next.fog.mixed(value, fog)) << 8
        };
        (blue, green, red) = (mixed(blue, low), mixed(green, middle), mixed(red, high));
    }
    let raw = output::packed(plane.format(), pipe.blend, old, [blue, green, red, alpha], shading.dither.then_some(at))?;
    Some((raw, deep))
}

/// 整数のチャンネルの 8.8 の語。
fn word_of(channel: u32) -> Option<u16> {
    Some(u16::from(u8::try_from(channel).ok()?) << 8)
}
