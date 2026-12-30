//! IDirect3DDevice9 の CreateTexture・CreateCubeTexture・CreateVolumeTexture。
//!
//! 実機 (guest/d3d9init.golden): 大きさ 0・16384 より大きい一辺・段の多すぎる数・使えない形式・MANAGED の動的なテクスチャ・DEFAULT で
//! ないか動的な描く先のテクスチャは D3DERR_INVALIDCALL で出力先に NULL を書く。段の数 0 は 1x1 までの全ての段。画素は 0 で始まる。
//!
//! 実機 (guest/d3d9cube.golden): 立方体は六つの面がそれぞれ全ての段を持ち、面ごとの領域を 32 バイトの倍数に揃えて順に並べる。形式 0 と、深度の
//! 使い道と、六つの面が 32 ビットに収まらない大きさも INVALIDCALL。
//!
//! 立体 (guest/d3d9volume.golden): 使い道は無しと動的だけで、形式 0 と深度の形式は作れない。

use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_raster::geom::Size;
use sake_winapi::args::{ComObject, D3dFormat, D3dPool, Flags, Number};
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::adapter::Tables;
use super::bits::{A8R8G8B8, Mip, X8R8G8B8, full_chain, level_size};
use super::calling::{Calling, NewChild, Wanted, device, refused, write_words};
use super::cases::D3d9Case;
use super::image::{Image, LARGEST, POOL_DEFAULT, POOL_MANAGED, POOL_SCRATCH, POOL_SYSTEMMEM, Pixels, USAGE_AUTOGEN, USAGE_DEPTHSTENCIL, USAGE_DYNAMIC, USAGE_RENDERTARGET};
use super::layout::{Faces, Layout};
use super::surface::Shape;
use super::texture::{Form, Request};
use crate::common::queries::Wanted as Checked;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// D3DFMT_D16。
const D16: u32 = 80;
/// 段を自動で作る描く先。
const AUTOGEN_TARGET: u32 = USAGE_AUTOGEN | USAGE_RENDERTARGET;
/// D3DUSAGE_DYNAMIC と D3DUSAGE_RENDERTARGET の組。
const DYNAMIC_TARGET: u32 = USAGE_DYNAMIC | USAGE_RENDERTARGET;

const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 作る段の形。拒む引数なら `None`。
///
/// # 契約
/// - 拒む: 測っていない使い道・置き場所・形式なら止まる
/// - 後: 拒む引数 (冒頭の一覧) なら `None`、他は大きい順の全ての段の形 @test(tests::refused_requests_have_no_levels) @test(tests::levels_halve_down_to_one) @test(sake::guests d3d9init::the_default_host_matches_windows)
pub fn planned(tables: &Tables, request: Request) -> Result<Option<Vec<Shape>>, Halt> {
    let shape = request.shape;
    let chain = full_chain(Size { width: shape.width, height: shape.height }).max(full_chain(Size { width: shape.depth, height: 1 }));
    let sized = [shape.width, shape.height, shape.depth].iter().all(|edge| (1..=LARGEST).contains(edge));
    let refused_pool = matches!((shape.usage, shape.pool), (USAGE_DYNAMIC, POOL_MANAGED) | (USAGE_RENDERTARGET, POOL_MANAGED | POOL_SYSTEMMEM) | (DYNAMIC_TARGET, POOL_DEFAULT));
    // 自動で作る段は見えず、一段だけのテクスチャになる。
    let auto = shape.usage & USAGE_AUTOGEN != 0;
    let most = if auto { 1 } else { chain };
    if !sized || request.levels > most || refused_pool {
        return Ok(None);
    }
    if request.form == Form::Cube {
        let bytes = shape.total_bytes().ok_or_else(|| broken("面のバイト数"))?;
        if shape.format == 0 || shape.usage & USAGE_DEPTHSTENCIL != 0 || shape.pool > POOL_SCRATCH || !Faces(Form::Cube.faces()).fits(bytes) {
            return Ok(None);
        }
    }
    // 立体のテクスチャは、動的でない使い道を持たず、深度の形式と SCRATCH の後の置き場所も持たない (guest/d3d9volume.golden)。
    let volume_refused = shape.format == 0 || shape.format == D16 || !matches!(shape.usage, 0 | USAGE_DYNAMIC) || shape.pool > POOL_SCRATCH;
    if request.form == Form::Volume && volume_refused {
        return Ok(None);
    }
    let scratch = request.form == Form::Volume && (shape.usage, shape.pool) == (0, POOL_SCRATCH);
    if !scratch && !matches!((shape.usage, shape.pool), (0, POOL_DEFAULT | POOL_MANAGED | POOL_SYSTEMMEM) | (USAGE_DYNAMIC | USAGE_RENDERTARGET | AUTOGEN_TARGET, POOL_DEFAULT) | (USAGE_DYNAMIC, POOL_SYSTEMMEM) | (USAGE_AUTOGEN, POOL_DEFAULT | POOL_MANAGED)) {
        return Err(refused(D3d9Case::TextureUsage));
    }
    match tables.creatable(Checked { usage: 0, resource: 3, format: shape.format }) {
        None => return Err(refused(D3d9Case::UnmeasuredCheck)),
        Some(false) => return Ok(None),
        Some(true) => {}
    }
    // DXT の一番大きい段は、幅も高さも塊の一辺の倍数 (guest/d3d9format.golden)。
    let (side, _) = shape.cell();
    if !shape.width.is_multiple_of(side) || !shape.height.is_multiple_of(side) {
        return Ok(None);
    }
    if !matches!(shape.format, A8R8G8B8 | X8R8G8B8) && shape.converted().is_none() {
        return Err(refused(D3d9Case::TextureFormat));
    }
    if shape.converted().is_some() && shape.usage & USAGE_RENDERTARGET != 0 {
        return Err(refused(D3d9Case::TextureUsage));
    }
    let count = if request.levels == 0 { most } else { request.levels };
    let mut shapes = Vec::new();
    for level in 0..count {
        shapes.push(Shape { width: level_size(shape.width, Mip(level)), height: level_size(shape.height, Mip(level)), depth: level_size(shape.depth, Mip(level)), ..shape });
    }
    Ok(Some(shapes))
}

/// 形 `form` の全ての面の段を置くゲストのメモリの並び。CPU が Lock できないテクスチャは `None` (ホストに持つ)。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットに収まらなければ止まる
/// - 後: Lock できるなら面の順の段の並び @test(tests::only_lockable_textures_take_guest_memory)
pub fn room(form: Form, shapes: &[Shape]) -> Result<Option<Layout>, Halt> {
    // 立体の段は、Lock できなくても UpdateTexture が写す先なので、ゲストのメモリに置く。
    let hidden = form != Form::Volume && shapes.iter().any(|shape| matches!((shape.usage, shape.pool), (0 | USAGE_RENDERTARGET | USAGE_AUTOGEN | AUTOGEN_TARGET, POOL_DEFAULT)));
    if hidden {
        return Ok(None);
    }
    let mut sizes = Vec::new();
    for shape in shapes {
        sizes.push(shape.total_bytes().ok_or_else(|| broken("面のバイト数"))?);
    }
    Faces(form.faces()).layout(&sizes).map(Some).ok_or_else(|| broken("テクスチャの全ての段のバイト数"))
}

/// 面の順の段の中身。`placed` は領域の先頭と、[`room`] の並び。`None` ならホストに持つ。
///
/// # 契約
/// - 拒む: 番地か面の大きさを扱えなければ止まる
/// - 後: 画素の全て 0 の、面の順の段 @test(tests::only_lockable_textures_take_guest_memory)
pub fn images(form: Form, shapes: &[Shape], placed: Option<(Va, &Layout)>) -> Result<Vec<Image>, Halt> {
    let mut all = Vec::new();
    for _ in 0..form.faces() {
        all.extend_from_slice(shapes);
    }
    match placed {
        None => {
            let mut made = Vec::new();
            for shape in all {
                made.push(Image::hosted(shape).ok_or_else(|| broken("CPU が Lock できない面の大きさ"))?);
            }
            Ok(made)
        }
        Some((base, layout)) => {
            let addresses = layout.addresses(base.get()).ok_or_else(|| broken("テクスチャの段の番地"))?;
            Ok(all.into_iter().zip(addresses).map(|(shape, at)| Image::new(shape, Pixels::Guest(Va::new(at)))).collect())
        }
    }
}

/// テクスチャを作る関数の借りる状態。
pub struct Planning<'a> {
    /// オブジェクトの表とゲストのメモリ。
    pub calling: Calling<'a>,
    /// 測った答えの表。
    pub tables: &'a Tables,
}

/// 一つの作る関数の、引数の読み方。
pub trait Texturing {
    /// 引数の組。
    type Args: PortableArgs;
    /// 関数の名前。
    const API: &'static str;

    /// 装置と、求めと、出力先と、共有のハンドル。
    fn request(args: Self::Args) -> (ComObject, Request, Va, Va);
}

/// [`Texturing`] の表の行。
pub struct Textured<T>(PhantomData<T>);

impl<T: Texturing> Operation for Textured<T> {
    type Args = T::Args;
    type State<'a> = Planning<'a>;
    type Ask = NewChild;
    type Next = Va;

    /// テクスチャを作る。
    ///
    /// # 契約
    /// - 拒む: 装置でない、共有のハンドル、測っていない使い道か形式、書けない出力先なら止まる
    /// - 後: 拒む引数なら INVALIDCALL と NULL、他は参照 1 の新しいテクスチャを作る頼み @test(tests::a_texture_is_made_only_when_it_can_be)
    fn start(state: Planning<'_>, args: T::Args) -> Result<Step<NewChild, Va>, Halt> {
        let Planning { calling: Calling { objects, mut guest }, tables } = state;
        let (this, request, out, shared) = T::request(args);
        device(objects, this.0)?;
        if shared.get() != 0 {
            return Err(refused(D3d9Case::SharedHandle));
        }
        let Some(shapes) = planned(tables, request)? else {
            write_words(&mut guest, out, &[0])?;
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        };
        Ok(Step::Ask(NewChild { api: T::API, device: this.0, kind: Wanted::Textured { request, shapes } }, out))
    }

    fn resume(mut state: Planning<'_>, out: Va, made: u32) -> Result<Step<NewChild, Va>, Halt> {
        write_words(&mut state.calling.guest, out, &[made])?;
        Ok(Step::Done(Answer::new(D3D_OK)))
    }
}

/// IDirect3DDevice9::CreateTexture。
pub struct FlatTexture;

impl Texturing for FlatTexture {
    type Args = (ComObject, Number, Number, Number, Flags, D3dFormat, D3dPool, Va, Va);
    const API: &'static str = "IDirect3DDevice9::CreateTexture";

    fn request((this, width, height, levels, usage, format, pool, out, shared): Self::Args) -> (ComObject, Request, Va, Va) {
        let shape = Shape { format: format.0, usage: usage.0, pool: pool.0, width: width.0, height: height.0, depth: 1 };
        (this, Request { form: Form::Flat, shape, levels: levels.0 }, out, shared)
    }
}

/// IDirect3DDevice9::CreateCubeTexture。
pub struct CubeTexture;

impl Texturing for CubeTexture {
    type Args = (ComObject, Number, Number, Flags, D3dFormat, D3dPool, Va, Va);
    const API: &'static str = "IDirect3DDevice9::CreateCubeTexture";

    fn request((this, edge, levels, usage, format, pool, out, shared): Self::Args) -> (ComObject, Request, Va, Va) {
        let shape = Shape { format: format.0, usage: usage.0, pool: pool.0, width: edge.0, height: edge.0, depth: 1 };
        (this, Request { form: Form::Cube, shape, levels: levels.0 }, out, shared)
    }
}

/// IDirect3DDevice9::CreateVolumeTexture。
pub struct VolumeTexture;

impl Texturing for VolumeTexture {
    type Args = (ComObject, Number, Number, Number, Number, Flags, D3dFormat, D3dPool, Va, Va);
    const API: &'static str = "IDirect3DDevice9::CreateVolumeTexture";

    fn request((this, width, height, depth, levels, usage, format, pool, out, shared): Self::Args) -> (ComObject, Request, Va, Va) {
        let shape = Shape { format: format.0, usage: usage.0, pool: pool.0, width: width.0, height: height.0, depth: depth.0 };
        (this, Request { form: Form::Volume, shape, levels: levels.0 }, out, shared)
    }
}
