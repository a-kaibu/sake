//! IDirect3DTexture9: 作ること、段の形、段の面、Lock。
//!
//! 実機 (guest/d3d9init.golden): 大きさ 0・16384 より大きい一辺・段の多すぎる数・使えない形式・MANAGED の動的なテクスチャ・DEFAULT で
//! ないか動的な描く先のテクスチャは D3DERR_INVALIDCALL で出力先に NULL を書く。段の数 0 は 1x1 までの全ての段。画素は 0 で始まる。

use sake_save::Save;
use sake::win::args::{ComObject, D3dFormat, D3dPool, Flags, Index, Number};
use std::rc::Rc;

use super::bits::{A8R8G8B8, X8R8G8B8, full_chain, level_size};
use super::object::counts::retain;
use super::device::USAGE_RENDERTARGET;
use super::image::{Image, POOL_DEFAULT, POOL_MANAGED, POOL_SYSTEMMEM, Pixels, Shape, Spot, lock_image, put_words, unlock_image};
use super::object::{Kind, Surface, give_child, new_object};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake_ddraw::d3d::Dirty;
use sake_raster::geom::Rect;
use sake::win::state;

/// D3DUSAGE_AUTOGENMIPMAP。
pub(super) const USAGE_AUTOGEN: u32 = 0x400;
/// 段を自動で作る描く先。
const AUTOGEN_TARGET: u32 = USAGE_AUTOGEN | USAGE_RENDERTARGET;
/// D3DTEXF_LINEAR。
const LINEAR: u32 = 2;
/// D3DUSAGE_DYNAMIC。
pub(super) const USAGE_DYNAMIC: u32 = 0x200;
/// D3DUSAGE_DYNAMIC と D3DUSAGE_RENDERTARGET の組。
const DYNAMIC_TARGET: u32 = USAGE_DYNAMIC | USAGE_RENDERTARGET;
/// テクスチャの一辺の最大 (D3DCAPS9 の MaxTextureWidth)。
pub(super) const LARGEST: u32 = 0x4000;
/// D3DRTYPE_TEXTURE。
const TYPE_TEXTURE: u32 = 3;

/// テクスチャの一つの段。
#[derive(Debug, Save)]
struct Level {
    /// 中身。
    #[save(1)]
    image: Image,
    /// 段の面のオブジェクト (GetSurfaceLevel が初めて要るときに作り、いつも同じものを返す)。
    #[save(2)]
    surface: Option<u32>,
}

/// IDirect3DTexture9 の状態。
#[derive(Debug, Save)]
pub(super) struct Texture {
    /// 装置のオブジェクト。
    #[save(1)]
    pub(super) device: u32,
    /// ゲストのメモリに置いた全ての段の領域の先頭。
    #[save(2)]
    pub(super) memory: Option<Va>,
    /// 段 (0 が最も大きい)。
    #[save(3)]
    levels: Vec<Level>,
    /// 一番大きい段の、最後の UpdateTexture か、MANAGED なら最後の描画から書き換えた所。
    #[save(4)]
    pub(super) dirty: Dirty<Rect<u32>>,
    /// 使う一番細かい段 (SetLOD)。
    #[save(5)]
    pub(super) lod: u32,
    /// 段を自動で作るときの取り方 (D3DTEXTUREFILTERTYPE)。
    #[save(6)]
    pub(super) filter: u32,
    /// 装置が標本する、MANAGED のテクスチャの一番大きい段の写し ([`super::update::refresh`] が描く前に合わせる)。他は空。
    #[save(7)]
    pub(super) shown: Rc<Vec<u8>>,
}

impl Texture {
    /// `level` 段の中身。
    pub(super) fn image(&self, level: usize) -> Option<&Image> {
        self.levels.get(level).map(|level| &level.image)
    }

    /// [`Texture::image`] の書き換えられる形。
    #[flux_rs::spec(fn(&mut Self, usize) -> Option<&mut Image>)]
    pub(super) fn image_mut(&mut self, level: usize) -> Option<&mut Image> {
        self.levels.get_mut(level).map(|level| &mut level.image)
    }

    /// 全ての段の中身。
    pub(super) fn images(&self) -> Vec<&Image> {
        self.levels.iter().map(|level| &level.image).collect()
    }

    /// GetDC で DC を貸している段が在るか。
    ///
    /// # 契約
    /// - 後: どれかの段が DC を貸していれば真 @test(sake::guests d3d9tex::the_default_host_matches_windows)
    pub(super) fn drawn_on(&self) -> bool {
        self.levels.iter().any(|level| level.image.drawn_on())
    }

    /// ただ一つの段の中身。
    pub(super) const fn only_level(&self) -> Option<&Image> {
        match self.levels.as_slice() {
            [level] => Some(&level.image),
            _ => None,
        }
    }

    /// 作った段の面のオブジェクト。
    pub(super) fn surfaces(&self) -> Vec<u32> {
        self.levels.iter().filter_map(|level| level.surface).collect()
    }
}

/// CreateTexture の引数の形。
#[derive(Clone, Copy, Debug)]
struct Request {
    /// 最も大きい段の形。
    shape: Shape,
    /// 求めた段の数 (0 は全て)。
    levels: u32,
}

/// 作る段の形。拒む引数なら `None`。
///
/// # 契約
/// - 拒む: 測っていない使い道・置き場所・形式なら `api` の `End`
/// - 後: 拒む引数 (冒頭の一覧) なら `None`、他は大きい順の全ての段の形 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (測っていない値は拒む)
fn planned(api: &'static str, request: Request) -> Result<Option<Vec<Shape>>, End> {
    let shape = request.shape;
    let chain = full_chain(shape.width, shape.height);
    let sized = shape.width != 0 && shape.height != 0 && shape.width <= LARGEST && shape.height <= LARGEST;
    let refused = matches!((shape.usage, shape.pool), (USAGE_DYNAMIC, POOL_MANAGED) | (USAGE_RENDERTARGET, POOL_MANAGED | POOL_SYSTEMMEM) | (DYNAMIC_TARGET, POOL_DEFAULT));
    // 自動で作る段は見えず、一段だけのテクスチャになる。
    let auto = shape.usage & USAGE_AUTOGEN != 0;
    let most = if auto { 1 } else { chain };
    if !sized || request.levels > most || refused {
        return Ok(None);
    }
    if !matches!((shape.usage, shape.pool), (0, POOL_DEFAULT | POOL_MANAGED | POOL_SYSTEMMEM) | (USAGE_DYNAMIC | USAGE_RENDERTARGET | AUTOGEN_TARGET, POOL_DEFAULT) | (USAGE_DYNAMIC, POOL_SYSTEMMEM) | (USAGE_AUTOGEN, POOL_DEFAULT | POOL_MANAGED)) {
        return Err(unsupported(api, D3d9Case::TextureUsage));
    }
    match super::adapter::texture_format(shape.format) {
        None => return Err(unsupported(api, D3d9Case::UnmeasuredCheck)),
        Some(false) => return Ok(None),
        Some(true) => {}
    }
    if !matches!(shape.format, A8R8G8B8 | X8R8G8B8) {
        return Err(unsupported(api, D3d9Case::TextureFormat));
    }
    let levels = if request.levels == 0 { most } else { request.levels };
    Ok(Some((0..levels).map(|level| Shape { width: level_size(shape.width, level), height: level_size(shape.height, level), ..shape }).collect()))
}

/// 段の中身を作る。Lock できるテクスチャは一つの領域に段を大きい順に詰めて置く。
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &[Shape]) -> Result<(Option<Va>, Vec<Level>), End>)]
fn build_levels(ctx: &mut Ctx<'_, '_, D3d9>, shapes: &[Shape]) -> Result<(Option<Va>, Vec<Level>), End> {
    let hidden = shapes.iter().any(|shape| matches!((shape.usage, shape.pool), (0 | USAGE_RENDERTARGET | USAGE_AUTOGEN | AUTOGEN_TARGET, POOL_DEFAULT)));
    if hidden {
        let levels = shapes.iter().map(|shape| Ok(Level { image: Image::hosted(*shape)?, surface: None })).collect::<Result<Vec<_>, End>>()?;
        return Ok((None, levels));
    }
    let mut total = 0u32;
    let mut starts = Vec::with_capacity(shapes.len());
    for shape in shapes {
        starts.push(total);
        total = total.checked_add(shape.bytes()?).ok_or(state("テクスチャの全ての段のバイト数"))?;
    }
    let base = ctx.surface_memory(total)?;
    let mut levels = Vec::with_capacity(shapes.len());
    for (shape, start) in shapes.iter().zip(starts) {
        let at = base.get().checked_add(start).ok_or(state("テクスチャの段の番地"))?;
        levels.push(Level { image: Image::new(*shape, Pixels::Guest(Va::new(at))), surface: None });
    }
    Ok((Some(base), levels))
}

/// IDirect3DDevice9::CreateTexture。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない使い道か形式、書けない出力先、尽きた資源なら `End`
/// - 後: 拒む引数なら INVALIDCALL と NULL、他は参照 1 の新しいテクスチャ @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, width, height, levels, usage, format, pool, out, shared): (ComObject, Number, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateTexture";
    ctx.dll().device(API, this.0)?;
    if shared.get() != 0 {
        return Err(unsupported(API, D3d9Case::SharedHandle));
    }
    let shape = Shape { format: format.0, usage: usage.0, pool: pool.0, width: width.0, height: height.0 };
    let Some(shapes) = planned(API, Request { shape, levels: levels.0 })? else {
        put_words(ctx, API, out.get(), &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    };
    let (memory, levels) = build_levels(ctx, &shapes)?;
    give_child(ctx, API, this.0, Kind::Texture(Texture { device: this.0, memory, levels, dirty: Dirty::all(shape.bounds()), lod: 0, filter: LINEAR, shown: Rc::default() }), out.get())
}

/// IDirect3DTexture9::GetType — D3DRTYPE_TEXTURE。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 3 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn texture_type(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().texture("IDirect3DTexture9::GetType", this.0)?;
    Ok(Reply::Return(TYPE_TEXTURE))
}

/// IDirect3DTexture9::GetLevelCount。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 段の数 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_level_count(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let levels = ctx.dll().texture("IDirect3DTexture9::GetLevelCount", this.0)?.levels.len();
    Ok(Reply::Return(u32::try_from(levels).map_err(|_| state("テクスチャの段の数"))?))
}

/// IDirect3DTexture9::GetLevelDesc。
///
/// # 契約
/// - 拒む: テクスチャでないか、書けない出力先なら `End`
/// - 後: 段が無ければ INVALIDCALL で何も書かず、在れば D3DSURFACE_DESC @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_level_desc(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture9::GetLevelDesc";
    let Some(desc) = ctx.dll().texture(API, this.0)?.image(sake::guest::host_len(level.0)).map(Image::desc) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    put_words(ctx, API, out.get(), &desc)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DTexture9::GetSurfaceLevel。同じ段はいつも同じ面で、面の参照はテクスチャの参照。
///
/// # 契約
/// - 拒む: テクスチャでないか、書けない出力先か、尽きた資源なら `End`
/// - 後: 段が無ければ NULL を書いて INVALIDCALL、在ればその段の面を書き、テクスチャの参照が一つ増える @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_surface_level(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture9::GetSurfaceLevel";
    let level = sake::guest::host_len(level.0);
    let Some(known) = ctx.dll().texture(API, this.0)?.levels.get(level).map(|level| level.surface) else {
        put_words(ctx, API, out.get(), &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    };
    let surface = if let Some(surface) = known {
        surface
    } else {
        let made = new_object(ctx, 0, Kind::Surface(Surface::Level { texture: this.0, level }))?;
        if let Some(level) = ctx.dll_mut().texture_mut(API, this.0)?.levels.get_mut(level) {
            level.surface = Some(made);
        }
        made
    };
    retain(ctx.dll_mut(), API, surface)?;
    put_words(ctx, API, out.get(), &[surface])?;
    Ok(Reply::Return(D3D_OK))
}

/// テクスチャ `this` の段 `level` の、Lock の相手としての場所。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 段が在ればその場所、無ければ `None` @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地と段の番号はどの値でも (表を引くだけ)
fn level_spot(d3d: &D3d9, api: &'static str, this: u32, level: u32) -> Result<Option<Spot>, End> {
    let level = sake::guest::host_len(level);
    Ok(d3d.texture(api, this)?.image(level).map(|_| Spot::Level(this, level)))
}

/// IDirect3DTexture9::LockRect。規則は [`lock_image`]。
///
/// # 契約
/// - 拒む: テクスチャでないか、[`lock_image`] が拒めば `End`
/// - 後: 段が無ければ INVALIDCALL、在ればその段の [`lock_image`] @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out, rect, flags): (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture9::LockRect";
    match level_spot(ctx.dll(), API, this.0, level.0)? {
        Some(spot) => Ok(Reply::Return(lock_image(ctx, API, spot, out.get(), rect.get(), flags.0)?)),
        None => Ok(Reply::Return(INVALIDCALL)),
    }
}

/// IDirect3DTexture9::UnlockRect。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 段が無ければ INVALIDCALL、在れば段は Lock していない @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn unlock_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, level): (ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture9::UnlockRect";
    match level_spot(ctx.dll(), API, this.0, level.0)? {
        Some(spot) => Ok(Reply::Return(unlock_image(ctx.dll_mut(), API, spot)?)),
        None => Ok(Reply::Return(INVALIDCALL)),
    }
}
