//! IDirect3DDevice9::DrawPrimitive と DrawPrimitiveUP: 状態と頂点から三角形を組み、[`super::raster`] で描く。
//!
//! 実機 (guest/d3d9draw.golden、guest/d3d9coord.golden、guest/d3d9state.golden、guest/d3d9frame.golden): 場面の中で一度描いた後は場面の外でも描き、個数 0 は何もせず D3D_OK。
//! 画素の規則は状態の組ごとに測ったものだけを持ち、他の組は止める。

use super::bits::{A8R8G8B8, X8R8G8B8};
use super::image::{POOL_DEFAULT, POOL_MANAGED, Pixels, Shape};
use super::object::settle;
use super::raster::{Blend, Canvas, Channels, Corner, Dye, Shade, Triangle};
use super::sample::{Address, Filter, Texture};
use super::state::{Field, State, Z_ENABLE};
use super::update::refresh;
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::single::trunc_i32;
use crate::win::state;

/// 画素を測った頂点の形 (D3DFVF)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Vertex {
    /// D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1。
    Plain,
    /// D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_SPECULAR | D3DFVF_TEX1。
    Specular,
}

impl Vertex {
    /// D3DFVF の語 `fvf` の形。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない形なら `None`
    /// - 後: 語の並びの形 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    const fn from_fvf(fvf: u32) -> Option<Self> {
        match fvf {
            0x144 => Some(Vertex::Plain),
            0x1C4 => Some(Vertex::Specular),
            _ => None,
        }
    }

    /// 頂点一つのバイト数。
    ///
    /// # 契約
    /// - 後: 並べた欄の長さの和
    #[flux_rs::spec(fn(Self) -> usize{v: v == 28 || v == 32})]
    const fn bytes(self) -> usize {
        match self {
            Vertex::Plain => 28,
            Vertex::Specular => 32,
        }
    }
}

/// 頂点の位置の大きさの限り。
const FARTHEST: f32 = 16384.0;

/// D3DTA_DIFFUSE。
const DIFFUSE: u32 = 0;
/// D3DTA_CURRENT (0 番の段では頂点の色)。
const CURRENT: u32 = 1;
/// D3DTA_TEXTURE。
const TEXTURE: u32 = 2;

/// 画素を測った値に決まっている描画の状態 (D3DRENDERSTATETYPE と値)。
const FIXED: [(usize, u32); 11] = [
    (8, 3),     // FILLMODE = SOLID
    (9, 2),     // SHADEMODE = GOURAUD
    (26, 0),    // DITHERENABLE
    (28, 0),    // FOGENABLE
    (52, 0),    // STENCILENABLE
    (128, 0),   // WRAP0
    (168, 0xF), // COLORWRITEENABLE
    (171, 1),   // BLENDOP = ADD
    (174, 0),   // SCISSORTESTENABLE
    (194, 0),   // SRGBWRITEENABLE
    (206, 0),   // SEPARATEALPHABLENDENABLE
];
/// 画素を測った値に決まっている標本の取り方 (D3DSAMPLERSTATETYPE と値)。
const FIXED_SAMPLER: [(usize, u32); 4] = [
    (7, 0),  // MIPFILTER = NONE
    (8, 0),  // MIPMAPLODBIAS
    (9, 0),  // MAXMIPLEVEL
    (11, 0), // SRGBTEXTURE
];

/// 0 番の段の、テクスチャの色の使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// テクスチャの色をそのまま。
    Plain,
    /// 頂点の色を掛ける。
    Modulate,
}

/// 0 番の段の、混ぜるときのアルファの元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opacity {
    /// テクスチャのアルファ。
    Texture,
    /// 頂点の一つ目の色のアルファ。
    Vertex,
    /// テクスチャのアルファと、頂点の一つ目の色のアルファの積。
    Product,
}

/// 描画の状態を読んだもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pipeline {
    /// 裏向きの三角形も描くか。
    back: bool,
    /// 描く先との混ぜ方。
    blend: Blend,
    /// テクスチャの色の使い方。
    stage: Stage,
    /// アルファの元。
    opacity: Opacity,
    /// 描く画素のアルファの下限 (アルファの試験、D3DCMP_GREATEREQUAL)。
    floor: Option<u8>,
    /// 頂点の二つ目の色を足すか。
    specular: bool,
    /// 横と縦の、テクスチャの外の扱い。
    address: [Address; 2],
    /// 標本の取り方。
    filter: Filter,
}

impl Pipeline {
    /// 状態 `state` の描き方。`depth` は深度の面を持つ装置か。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない組なら `None`
    /// - 後: 状態の値の描き方 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 状態はどの値でも (測っていない組は拒む)
    #[flux_rs::spec(fn(&State, bool) -> Option<Self>)]
    fn of(state: &State, depth: bool) -> Option<Self> {
        let render = |index: usize| state.value(Field::Render(index));
        let stage = |index: usize| state.value(Field::Stage(0, index));
        let sampler = |index: usize| state.value(Field::Sampler(0, index));
        let fixed = FIXED.iter().all(|(index, value)| render(*index) == Some(*value));
        let plain = FIXED_SAMPLER.iter().all(|(index, value)| sampler(*index) == Some(*value));
        // 深度の面が無ければ深度の検査は無い。
        let flat = !depth || state.value(Z_ENABLE) == Some(0);
        let last = state.value(Field::Stage(1, 1)) == Some(1);
        if !(fixed && plain && flat && last) {
            return None;
        }
        let back = match render(22)? {
            1 => true,
            3 => false,
            _ => return None,
        };
        let blend = match (render(27)?, render(19)?, render(20)?) {
            (0, _, _) => Blend::Replace,
            (1, 2, 2) => Blend::Sum,
            (1, 5, 6) => Blend::Over,
            (1, 5, 2) => Blend::Glow,
            _ => return None,
        };
        // COLOROP・COLORARG1・COLORARG2。
        let color = match (stage(1)?, stage(2)?, stage(3)?) {
            (2, TEXTURE, _) => Stage::Plain,
            (4, TEXTURE, DIFFUSE | CURRENT) => Stage::Modulate,
            _ => return None,
        };
        // ALPHAOP・ALPHAARG1・ALPHAARG2。
        let opacity = match (stage(4)?, stage(5)?, stage(6)?) {
            (2, TEXTURE, _) => Opacity::Texture,
            (2, DIFFUSE, _) => Opacity::Vertex,
            (4, DIFFUSE, TEXTURE) => Opacity::Product,
            _ => return None,
        };
        // ALPHATESTENABLE・ALPHAREF・ALPHAFUNC。
        let floor = match (render(15)?, render(24)?, render(25)?) {
            (0, _, _) => None,
            (1, least, 7) => Some(u8::try_from(least).ok()?),
            _ => return None,
        };
        let address = |index: usize| match sampler(index)? {
            1 => Some(Address::Wrap),
            3 => Some(Address::Clamp),
            _ => None,
        };
        // MAGFILTER と MINFILTER。
        let filter = match (sampler(5)?, sampler(6)?) {
            (1, 1) => Filter::Point,
            (2, 2) => Filter::Linear,
            _ => return None,
        };
        Some(Pipeline { back, blend, stage: color, opacity, floor, specular: render(29)? != 0, address: [address(1)?, address(2)?], filter })
    }
}

/// 形 `vertex` の頂点一つのバイト列から。
///
/// # 契約
/// - 拒む: 短いか、奥行きが 0 から 1 でないか、同次座標の逆数が 1 でないか、位置が ±16384 の外なら `None`
/// - 後: 位置は 1/256 画素へ、半分は偶数へ丸めたもの @test(sake::guests d3d9draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (測っていない頂点は拒む)
#[flux_rs::spec(fn(&[u8], Vertex) -> Option<Corner>)]
fn corner(bytes: &[u8], vertex: Vertex) -> Option<Corner> {
    let mut words = bytes.as_chunks::<4>().0.iter().copied();
    let [x, y, z, rhw] = [words.next()?, words.next()?, words.next()?, words.next()?].map(f32::from_le_bytes);
    let color = words.next()?;
    let glow = match vertex {
        Vertex::Plain => [0; 4],
        Vertex::Specular => words.next()?,
    };
    let uv = [words.next()?, words.next()?].map(f32::from_le_bytes);
    let near = |at: f32| at.abs() <= FARTHEST;
    if !(0.0..=1.0).contains(&z) || rhw != 1.0 || !near(x) || !near(y) || !uv.iter().copied().all(near) {
        return None;
    }
    let snap = |at: f32| i64::from(trunc_i32((at * 256.0).round_ties_even()));
    Some(Corner { x: snap(x), y: snap(y), place: [x, y], color, glow, uv })
}

/// 位置がどれも 1/256 画素の格子の上に在るか。
///
/// # 契約
/// - 後: 丸めて動いた頂点が無ければ真
#[flux_rs::spec(fn(&[Corner; _]) -> bool)]
fn exact(corners: &[Corner; 3]) -> bool {
    corners.iter().flat_map(|corner| corner.place).all(|at| (at * 256.0).fract() == 0.0)
}

/// 座標が横の位置だけで u、縦の位置だけで v の決まる、辺の一つずつが縦と横の三角形か。
///
/// # 契約
/// - 後: 矩形を斜めに分けた半分なら真 (guest/d3d9coord.golden の測った形)
#[flux_rs::spec(fn(&[Corner; _]) -> bool)]
fn half_of_rectangle([a, b, c]: &[Corner; 3]) -> bool {
    let (mut upright, mut level) = (false, false);
    for (one, other) in [(a, b), (b, c), (c, a)] {
        let ([u, v], [s, t]) = (one.uv, other.uv);
        if one.x == other.x {
            upright = true;
            if u.to_bits() != s.to_bits() {
                return false;
            }
        }
        if one.y == other.y {
            level = true;
            if v.to_bits() != t.to_bits() {
                return false;
            }
        }
    }
    upright && level
}

/// 形 `shape` で画素 `pixels` のテクスチャの標本の元。
///
/// # 契約
/// - 拒む: 大きさが 16 ビットに収まらないか、点の標本で大きさが 2 の冪でなければ `None`
/// - 後: 状態の取り方で標本するテクスチャ @test(sake::guests d3d9draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(Shape, &[u8], Pipeline) -> Option<Texture>)]
fn sampled(shape: Shape, pixels: &[u8], pipeline: Pipeline) -> Option<Texture<'_>> {
    if pipeline.filter == Filter::Point && !(shape.width.is_power_of_two() && shape.height.is_power_of_two()) {
        return None;
    }
    Some(Texture {
        width: u16::try_from(shape.width).ok()?,
        height: u16::try_from(shape.height).ok()?,
        texels: pixels.as_chunks::<4>().0,
        alpha: shape.format == A8R8G8B8,
        address: pipeline.address,
        filter: pipeline.filter,
    })
}

/// 据えたテクスチャの標本を取れるようにする。返すのは、動的なテクスチャのゲストのメモリに在る画素の写し。
///
/// # 契約
/// - 拒む: DEFAULT でも MANAGED でもないか段が一つでないか Lock しているテクスチャ、読めない画素なら `api` の `End`
/// - 後: 動的なテクスチャならその画素の全て、他は空。MANAGED なら装置の写しが今の画素 ([`refresh`]) @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<Vec<u8>, End>)]
fn guest_texels(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, texture: u32) -> Result<Vec<u8>, End> {
    let level = ctx.dll().texture(api, texture)?.image(0);
    let level = level.filter(|image| image.idle() && matches!(image.shape.pool, POOL_DEFAULT | POOL_MANAGED)).ok_or(unsupported(api, D3d9Case::DrawTexture))?;
    match level.memory() {
        None => Ok(Vec::new()),
        Some(_) if level.shape.pool == POOL_MANAGED => refresh(ctx, api, texture).map(|()| Vec::new()),
        Some(from) => {
            let len = host_len(level.shape.bytes()?);
            abi::read_vec(ctx.process(), ctx.env(), from, len).or_unsupported(api, D3d9Case::UnreadableArgs)
        }
    }
}

/// 三角形 `corners` の画素の元の色。
///
/// # 契約
/// - 拒む: 画素を測っていない頂点の組なら `None`
/// - 後: テクスチャが無ければ頂点の色、在ればその標本と頂点の二つの色 @test(sake::guests d3d9draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Corner; _], Option<Texture>, Pipeline) -> Option<Shade>)]
fn shade<'a>(corners: &[Corner; 3], texture: Option<Texture<'a>>, pipeline: Pipeline) -> Option<Shade<'a>> {
    let [Corner { color, glow, .. }, ..] = corners;
    let (color, glow): (Channels<u8>, Channels<u8>) = (*color, if pipeline.specular { *glow } else { [0; 4] });
    let same = corners.iter().all(|corner| corner.color == color);
    // 頂点ごとに違う二つ目の色と、テクスチャの無い面に足すことは測っていない。
    if pipeline.specular && (texture.is_none() || !corners.iter().all(|corner| corner.glow == glow)) {
        return None;
    }
    match (texture, same) {
        (None, true) => Some(Shade::Flat(color)),
        (None, false) if exact(corners) => Some(Shade::Diffuse),
        (Some(texture), _) if exact(corners) && half_of_rectangle(corners) && (same || (pipeline.stage, pipeline.opacity) == (Stage::Plain, Opacity::Texture)) => {
            let [blue, green, red, own] = color;
            let (over, alpha) = match pipeline.opacity {
                Opacity::Texture => (u8::MAX, None),
                Opacity::Vertex => (u8::MAX, Some(own)),
                Opacity::Product => (own, None),
            };
            let tint = match pipeline.stage {
                Stage::Plain => [u8::MAX, u8::MAX, u8::MAX, over],
                Stage::Modulate => [blue, green, red, over],
            };
            Some(Shade::Texture { texture, dye: Dye { tint, glow, alpha } })
        }
        (None | Some(_), _) => None,
    }
}

/// `kind` の並びの `index` 番の三角形の、頂点の番号。
///
/// # 契約
/// - 拒む: 三角形の並び (4)・帯 (5)・扇 (6) でなければ `None`
/// - 後: 並びは続く三つずつ。帯は一つずつずらした三つで、奇数番は向きが揃うよう初めの二頂点を入れ替える。扇はどれも最初の頂点から始める @kani(d3d9_primitive_corners) @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (測っていない種類は拒む)
#[flux_rs::spec(fn(u32, usize) -> Option<[usize; 3]>)]
pub(super) const fn numbers(kind: u32, index: usize) -> Option<[usize; 3]> {
    let (next, last) = (index.saturating_add(1), index.saturating_add(2));
    match kind {
        4 => {
            let first = index.saturating_mul(3);
            Some([first, first.saturating_add(1), first.saturating_add(2)])
        }
        5 if index.is_multiple_of(2) => Some([index, next, last]),
        5 => Some([next, index, last]),
        6 => Some([0, next, last]),
        _ => None,
    }
}

/// 頂点 `corners` を `kind` の並びで三角形に分ける。
///
/// # 契約
/// - 拒む: [`numbers`] の拒む種類なら `None`
/// - 後: 頂点の足りる限りの、描く順の三角形 @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (測っていない種類は拒む)
#[flux_rs::spec(fn(u32, &[Corner]) -> Option<Vec<[Corner; _]>>)]
fn triangles(kind: u32, corners: &[Corner]) -> Option<Vec<[Corner; 3]>> {
    let mut made = Vec::new();
    for index in 0..corners.len() {
        let [a, b, c] = numbers(kind, index)?;
        let (Some(a), Some(b), Some(c)) = (corners.get(a), corners.get(b), corners.get(c)) else {
            break;
        };
        made.push([*a, *b, *c]);
    }
    Some(made)
}

/// 装置 `this` が今描けるか。
///
/// 実機 (guest/d3d9view.golden・guest/d3d9state.golden): 場面の外の描画は、装置が場面の中で一度も描いていない間だけ D3DERR_INVALIDCALL。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 場面の中か、場面の中で描いたことがあれば真で、場面の中なら描いたことを覚える @test(sake::guests d3d9view::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<bool, End>)]
fn admitted(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<bool, End> {
    let state = &mut d3d.device_mut(api, this)?.state;
    state.drew |= state.scene;
    Ok(state.drew)
}

/// 装置 `this` の描く先に、頂点の並び `vertices` (頂点一つは `stride` バイト) の `kind` を描く。
///
/// # 契約
/// - 拒む: 装置でないか、画素を測っていない状態・テクスチャ・頂点なら `api` の `End`
/// - 後: 描く先の視野の中の覆った画素が、状態の描き方の色になる @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9coord::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 動的なテクスチャを読むために `Env::mem` で書き換えられる形で借りる。描く先は変えない
///
/// 篩型で絞らない: 引数はどの値でも (測っていない組は拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32, &[u8], usize) -> Result<(), End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, kind: u32, vertices: &[u8], stride: usize) -> Result<(), End> {
    let device = ctx.dll().device(api, this)?;
    let pipeline = Pipeline::of(&device.state, device.depth.is_some()).ok_or(unsupported(api, D3d9Case::DrawState))?;
    let (target, bound, viewport) = (device.target, device.state.texture(0), device.viewport);
    let vertex = Vertex::from_fvf(device.state.fvf).filter(|vertex| stride >= vertex.bytes()).ok_or(unsupported(api, D3d9Case::DrawVertex))?;
    let corners: Option<Vec<Corner>> = vertices.chunks_exact(stride).map(|bytes| corner(bytes, vertex)).collect();
    let corners = corners.ok_or(unsupported(api, D3d9Case::DrawVertex))?;
    let triangles = triangles(kind, &corners).ok_or(unsupported(api, D3d9Case::DrawPrimitiveKind))?;
    let copied = match bound {
        Some(texture) => guest_texels(ctx, api, texture)?,
        None => Vec::new(),
    };
    let d3d = ctx.dll_mut();
    let shape = d3d.image(api, target)?.shape;
    // アルファの無い描く先のアルファの試験は測っていない。
    if !matches!((shape.format, pipeline.floor), (X8R8G8B8, None) | (A8R8G8B8, _)) {
        return Err(unsupported(api, D3d9Case::DrawState));
    }
    // 左上から始まらない視野は、テクスチャの座標の端数を変える。その値は測っていない。
    let clip = viewport.drawn(shape);
    if bound.is_some() && !viewport.cornered(shape) {
        return Err(unsupported(api, D3d9Case::DrawState));
    }
    let (Ok(width), Ok(height)) = (u16::try_from(shape.width), u16::try_from(shape.height)) else {
        return Err(state("描く先の大きさ"));
    };
    let Pixels::Host(pixels) = &mut d3d.image_mut(api, target)?.pixels else {
        return Err(state("描く先の画素がホストに無い"));
    };
    let mut pixels = std::mem::take(pixels);
    let done = paint_all(d3d, api, bound.map(|texture| (texture, copied.as_slice())), pipeline, &triangles, &mut Canvas { width, height, alpha: shape.format == A8R8G8B8, clip, pixels: pixels.as_chunks_mut::<4>().0 });
    if let Pixels::Host(place) = &mut d3d.image_mut(api, target)?.pixels {
        *place = pixels;
    }
    done
}

/// 三角形を全て `canvas` に描く。`bound` は据えたテクスチャと、[`guest_texels`] の写し。
///
/// # 契約
/// - 拒む: 画素を測っていないテクスチャか頂点なら `api` の `End`
/// - 後: 並びの順に描いた画素 @test(sake::guests d3d9draw::the_default_host_matches_windows)
/// - 変える: canvas
/// - 失敗: 何も変えない
/// - 順序: 全ての三角形の色を決めてから描く
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&D3d9, &str, Option<(u32, &[u8])>, Pipeline, &[[Corner; _]], &mut Canvas) -> Result<(), End>)]
fn paint_all(d3d: &D3d9, api: &'static str, bound: Option<(u32, &[u8])>, pipeline: Pipeline, triangles: &[[Corner; 3]], canvas: &mut Canvas<'_>) -> Result<(), End> {
    let texture = match bound {
        None => None,
        Some((bound, copied)) => {
            let bound = d3d.texture(api, bound)?;
            let level = bound.image(0).ok_or(unsupported(api, D3d9Case::DrawTexture))?;
            let pixels = match &level.pixels {
                Pixels::Host(pixels) => pixels.as_slice(),
                Pixels::Guest(_) if level.shape.pool == POOL_MANAGED => bound.shown.as_slice(),
                Pixels::Guest(_) => copied,
                Pixels::Depth => return Err(state("深度の画素のテクスチャ")),
            };
            Some(sampled(level.shape, pixels, pipeline).ok_or(unsupported(api, D3d9Case::DrawTexture))?)
        }
    };
    let shades: Option<Vec<Shade<'_>>> = triangles.iter().map(|corners| shade(corners, texture, pipeline)).collect();
    for (corners, shade) in triangles.iter().zip(shades.ok_or(unsupported(api, D3d9Case::DrawVertex))?) {
        if let Some(triangle) = Triangle::new(*corners, pipeline.back) {
            canvas.paint(&triangle, &shade, pipeline.blend, pipeline.floor);
        }
    }
    Ok(())
}

/// `kind` の `count` 個の図形の頂点の数。
///
/// # 契約
/// - 拒む: 三角形の並び (4)・帯 (5)・扇 (6) でないか、数が 32 ビットに収まらなければ `api` の `End`
/// - 後: 並びなら三つずつ、帯と扇なら二つと一つずつ @test(sake::guests d3d9draw::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (測っていない種類は拒む)
#[flux_rs::spec(fn(&str, u32, u32) -> Result<u32, End>)]
fn vertex_count(api: &'static str, kind: u32, count: u32) -> Result<u32, End> {
    let vertices = match kind {
        4 => count.checked_mul(3),
        5 | 6 => count.checked_add(2),
        _ => return Err(unsupported(api, D3d9Case::DrawPrimitiveKind)),
    };
    vertices.ok_or(unsupported(api, D3d9Case::DrawVertex))
}

/// IDirect3DDevice9::DrawPrimitive。
///
/// # 契約
/// - 拒む: 装置でない、流れの無い、[`draw`] の拒む描き方、頂点バッファの外の頂点なら `End`
/// - 後: 個数 0 なら何もせず D3D_OK、[`admitted`] でなければ INVALIDCALL、他は `start` 番からの頂点で [`draw`] した D3D_OK @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いたことを覚えた後で止まる。頂点を読むために `Env::mem` で書き換えられる形で借りる。描く先は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn draw_primitive(ctx: &mut Ctx<'_, '_, D3d9>, (this, kind, start, count): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::DrawPrimitive";
    let stream = ctx.dll().device(API, this)?.state.stream;
    if count == 0 {
        return Ok(Reply::Return(D3D_OK));
    }
    let vertices = vertex_count(API, kind, count)?;
    if !admitted(ctx.dll_mut(), API, this)? {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let outside = || unsupported(API, D3d9Case::DrawVertex);
    let stream = stream.ok_or_else(outside)?;
    let buffer = ctx.dll().vertex_buffer(API, stream.buffer)?;
    let first = start.checked_mul(stream.stride).and_then(|skip| skip.checked_add(stream.offset));
    let bytes = vertices.checked_mul(stream.stride);
    let (Some(first), Some(bytes)) = (first, bytes) else {
        return Err(outside());
    };
    if first.checked_add(bytes).is_none_or(|end| end > buffer.length) {
        return Err(outside());
    }
    let from = Va::new(buffer.base.get().checked_add(first).ok_or(state("頂点の番地"))?);
    let bytes = abi::read_vec(ctx.process(), ctx.env(), from, host_len(bytes)).or_unsupported(API, D3d9Case::UnreadableArgs)?;
    draw(ctx, API, this, kind, &bytes, host_len(stream.stride))?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の頂点の流れの 0 番を外す。
///
/// # 契約
/// - 拒む: 装置でないか、前の頂点バッファを消せなければ `End`
/// - 後: 流れの元が無い。前に据えていた参照の無い頂点バッファは消える @test(sake::guests d3d9view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で前の頂点バッファを消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<(), End>)]
fn unbind_stream(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<(), End> {
    match ctx.dll_mut().device_mut(api, this)?.state.stream.take() {
        Some(before) => settle(ctx, api, before.buffer),
        None => Ok(()),
    }
}

/// IDirect3DDevice9::DrawPrimitiveUP — ゲストのメモリの頂点で描く。
///
/// # 契約
/// - 拒む: 装置でない、[`draw`] の拒む描き方、読めない頂点なら `End`
/// - 後: [`admitted`] でなければ INVALIDCALL で何も変わらず、他は `vertices` からの頂点で [`draw`] した (個数 0 なら何も描かない) D3D_OK で、頂点の流れの 0 番は無くなる @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描いた後で、前の流れの頂点バッファを消す途中で止まる
/// - 順序: 描いてから頂点の流れを外す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn draw_primitive_up(ctx: &mut Ctx<'_, '_, D3d9>, (this, kind, count, vertices, stride): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::DrawPrimitiveUP";
    ctx.dll().device(API, this)?;
    if count == 0 {
        unbind_stream(ctx, API, this)?;
        return Ok(Reply::Return(D3D_OK));
    }
    let bytes = vertex_count(API, kind, count)?.checked_mul(stride).ok_or(unsupported(API, D3d9Case::DrawVertex))?;
    if !admitted(ctx.dll_mut(), API, this)? {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(vertices), host_len(bytes)).or_unsupported(API, D3d9Case::UnreadableArgs)?;
    draw(ctx, API, this, kind, &bytes, host_len(stride))?;
    unbind_stream(ctx, API, this)?;
    Ok(Reply::Return(D3D_OK))
}
