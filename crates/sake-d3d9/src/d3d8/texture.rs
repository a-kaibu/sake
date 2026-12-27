//! IDirect3DTexture8・IDirect3DCubeTexture8・IDirect3DVolumeTexture8: 作ること、段の形、段の Lock、書き換えた所。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 段の数 0 は 1x1 までの全ての段。作れない形はどれも D3DERR_INVALIDCALL で NULL を書く。
//! DEFAULT の動的でないテクスチャは Lock できない。

pub(super) use sake_d3d9_core::d3d8::update::Layout;
mod lock;

pub(super) use self::lock::{lock_texture, unlock_texture, lock_cube, unlock_cube, add_dirty_rect, add_dirty_cube, set_lod, get_lod};

use sake_save::Save;
use sake::win::args::{ComObject, D3dFormat, D3dPool, Flags, Index, Number, ValueType};
use sake_ordered::BTreeMap;

use super::adapter::creatable;
use sake_d3d9_core::d3d8::texture::{Form, Mips, Offsets, Subresource, USAGE_DYNAMIC};
use super::image::{Area, Image, Lock, POOL_DEFAULT, POOL_MANAGED, POOL_SCRATCH, POOL_SYSTEMMEM, Place, Shape, Spot, Span, USAGE_RENDERTARGET, lock_spot, packing, put_words, read_span, unlock_spot};
use super::object::{Kind, Level, new_object, retain};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::Dirty;
use sake::win::state;

/// 立体のテクスチャの、測った一辺の限り。
const VOLUME_EXTENT: u32 = 2049;

/// テクスチャの状態。
#[derive(Debug, Save)]
pub(super) struct Texture {
    /// 種類。
    #[save(1)]
    pub(super) layout: Layout,
    /// 段の数。
    #[save(2)]
    pub(super) levels: u32,
    /// 段。立方体は面ごとに続く。
    #[save(3)]
    pub(super) images: Vec<Image>,
    /// 全ての段を置いたゲストのメモリの先頭。
    #[save(4)]
    pub(super) memory: Option<Va>,
    /// 使う最も細かい段。
    #[save(5)]
    pub(super) lod: u32,
    /// SYSTEMMEM の平らなテクスチャの、書き換えた所。
    #[save(6)]
    pub(super) dirty: Vec<Dirty<Area>>,
    /// 渡した段の面と立体の段。
    #[save(7)]
    pub(super) handed: BTreeMap<usize, u32>,
}

impl Texture {
    /// 初めの段の形。
    ///
    /// # 契約
    /// - 拒む: 段が無ければ `None`
    /// - 後: 形 @test(sake::guests d3d8lock::the_default_host_matches_windows)
    pub(super) fn first(&self) -> Option<Shape> {
        self.images.first().map(|image| image.shape)
    }

    /// 段の並び。
    ///
    /// # 契約
    /// - 後: 種類と段の数 @test(sake::guests d3d8init::the_default_host_matches_windows)
    const fn mips(&self) -> Mips {
        Mips { layout: self.layout, levels: self.levels }
    }

    /// 段 `index` の範囲 `span` を書き換えた所に足す。
    ///
    /// # 契約
    /// - 後: SYSTEMMEM のテクスチャの (立方体なら面ごとの) 初めの段なら、範囲の段の中の部分を足した。他は何も変えない @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8reset::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, usize, &Span))]
    pub(super) fn touch(&mut self, index: usize, span: &Span) {
        let Some(shape) = self.first().filter(|shape| shape.pool == POOL_SYSTEMMEM) else {
            return;
        };
        let mips = self.mips();
        for (face, dirty) in (0..).zip(self.dirty.iter_mut()) {
            if let (true, Some(part)) = (mips.index(Subresource { face, level: 0 }) == Some(index), span.within(shape)) {
                dirty.add(shape.area(), part);
            }
        }
    }
}

/// 使い道と置き場所と形式で作れるか。
///
/// # 契約
/// - 拒む: 測っていない組なら `api` の `End`
/// - 後: 描く先は DEFAULT だけ、動的は MANAGED でなく、立体は描く先にならず、形式は CheckDeviceFormat の受けるもの。A2R10G10B10・A16B16G16R16・L16 と 110 から 116 の形式は、CheckDeviceFormat が受けても DEFAULT だけ。平らな SCRATCH は画素の並びのある形式の全て @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
fn allowed(form: Form, api: &'static str) -> Result<bool, End> {
    let Shape { format, usage, pool, width, height, depth, .. } = form.shape;
    let unmeasured = unsupported(api, D3d8Case::TextureShape);
    if form.layout == Layout::Volume && width.max(height).max(depth) > VOLUME_EXTENT {
        return Err(unmeasured);
    }
    let placed = match (usage, pool) {
        (0, POOL_DEFAULT..=POOL_SCRATCH) | (USAGE_DYNAMIC, POOL_DEFAULT | POOL_SYSTEMMEM) => true,
        (USAGE_RENDERTARGET, POOL_DEFAULT) => form.layout != Layout::Volume,
        (USAGE_RENDERTARGET | USAGE_DYNAMIC, POOL_SCRATCH) | (0x201, _) => return Err(unmeasured),
        _ => false,
    };
    let flat = form.layout == Layout::Flat;
    if matches!(format, 35 | 36 | 81 | 110..=116) && (flat || (placed, pool) == (true, POOL_MANAGED)) {
        return Ok(placed && pool == POOL_DEFAULT);
    }
    let known = creatable((form.rendered(), form.layout.resource()), format);
    if !placed {
        return Ok(false);
    }
    let Some(known) = known else { return Err(unmeasured) };
    match (known, pool) {
        (true, _) => Ok(true),
        (false, POOL_DEFAULT..=POOL_SYSTEMMEM) => Ok(false),
        // 自分のメモリの平らなテクスチャは、アダプタの作れない形式でも、画素の並びがあれば作れる。
        (false, POOL_SCRATCH) if flat => Ok(packing(format).is_some()),
        (false, _) => Err(unmeasured),
    }
}

/// 装置 `this` に、頼み `form` のテクスチャを作り、番地を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でない、測っていない形、尽きた資源、書けない出力先なら `api` の `End`
/// - 後: 参照 1 のテクスチャ (中身は 0) を書いて D3D_OK。作れない形は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — テクスチャを作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Form, u32) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, form: Form, out: u32) -> Result<Reply, End> {
    ctx.dll().device(api, this)?;
    let Some(levels) = form.level_count().filter(|_| form.shape.pool <= POOL_SCRATCH) else {
        put_words(ctx, api, out, &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    };
    if !allowed(form, api)? {
        put_words(ctx, api, out, &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    let (images, memory) = place_levels(ctx, form, levels)?;
    let dirty = (0..form.layout.faces()).map(|_| Dirty::all(form.shape.area())).collect();
    let texture = Texture { layout: form.layout, levels, images, memory, lod: 0, dirty, handed: BTreeMap::new() };
    let made = new_object(ctx, 1, Some(this), Kind::Texture(texture))?;
    put_words(ctx, api, out, &[made])?;
    Ok(Reply::Return(D3D_OK))
}

/// 頼み `form` の `levels` 段の中身。
///
/// # 契約
/// - 拒む: 尽きた資源か、32 ビットに収まらない大きさなら `End`
/// - 後: 段と、CPU が Lock できるなら全ての段を続けて置いたゲストのメモリ (DEFAULT で動的でなければホスト) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, Form, u32) -> Result<(Vec<Image>, Option<Va>), End>)]
fn place_levels(ctx: &mut Ctx<'_, '_, D3d8>, form: Form, levels: u32) -> Result<(Vec<Image>, Option<Va>), End> {
    let shapes = form.shapes(levels);
    let mut images = Vec::with_capacity(shapes.len());
    if form.is_hosted() {
        for shape in shapes {
            images.push(Image::hosted(shape)?);
        }
        return Ok((images, None));
    }
    let offsets = Offsets::of(&shapes).ok_or(state("テクスチャのバイト数"))?;
    let base = ctx.surface_memory(offsets.total)?;
    for (shape, address) in shapes.into_iter().zip(offsets.at(base.get())) {
        images.push(Image::new(shape, Place::Guest(Va::new(address.ok_or(state("テクスチャの段の番地"))?))));
    }
    Ok((images, Some(base)))
}

/// IDirect3DDevice8::CreateTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない形、尽きた資源、書けない出力先なら `End`
/// - 後: 平らなテクスチャを書いて D3D_OK。作れない形は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Number, Number, Number, Flags, D3dFormat, D3dPool, Va)) -> Result<Reply, End>)]
pub(super) fn create_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, width, height, levels, usage, format, pool, out): (ComObject, Number, Number, Number, Flags, D3dFormat, D3dPool, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateTexture";
    create(ctx, API, this.0, Form { layout: Layout::Flat, levels: levels.0, shape: Shape { format: format.0, usage: usage.0, pool: pool.0, samples: 0, width: width.0, height: height.0, depth: 1 } }, out.get())
}

/// IDirect3DDevice8::CreateCubeTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない形、尽きた資源、書けない出力先なら `End`
/// - 後: 六つの面を持つテクスチャを書いて D3D_OK。作れない形は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Number, Number, Flags, D3dFormat, D3dPool, Va)) -> Result<Reply, End>)]
pub(super) fn create_cube_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, edge, levels, usage, format, pool, out): (ComObject, Number, Number, Flags, D3dFormat, D3dPool, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateCubeTexture";
    create(ctx, API, this.0, Form { layout: Layout::Cube, levels: levels.0, shape: Shape { format: format.0, usage: usage.0, pool: pool.0, samples: 0, width: edge.0, height: edge.0, depth: 1 } }, out.get())
}

/// IDirect3DDevice8::CreateVolumeTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない形、尽きた資源、書けない出力先なら `End`
/// - 後: 立体のテクスチャを書いて D3D_OK。作れない形は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Number, Number, Number, Number, Flags, D3dFormat, D3dPool, Va)) -> Result<Reply, End>)]
pub(super) fn create_volume_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, width, height, depth, levels, usage, format, pool, out): (ComObject, Number, Number, Number, Number, Flags, D3dFormat, D3dPool, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CreateVolumeTexture";
    create(ctx, API, this.0, Form { layout: Layout::Volume, levels: levels.0, shape: Shape { format: format.0, usage: usage.0, pool: pool.0, samples: 0, width: width.0, height: height.0, depth: depth.0 } }, out.get())
}

/// IDirect3DBaseTexture8::GetLevelCount。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 段の数 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_level_count(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DBaseTexture8::GetLevelCount";
    Ok(Reply::Return(ctx.dll().texture(API, this.0)?.levels))
}

/// IDirect3DTexture8::GetLevelDesc — 立方体と立体のテクスチャも同じ。
///
/// # 契約
/// - 拒む: テクスチャでないか、書けない出力先なら `End`
/// - 後: 段の D3DSURFACE_DESC (立体は D3DVOLUME_DESC) を書いて D3D_OK。無い段は何も書かず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_level_desc(ctx: &mut Ctx<'_, '_, D3d8>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture8::GetLevelDesc";
    let texture = ctx.dll().texture(API, this.0)?;
    let Some(image) = texture.mips().index(Subresource { face: 0, level: level.0 }).and_then(|index| texture.images.get(index)) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let words = if texture.layout == Layout::Volume { image.shape.volume_desc().ok_or(state("面のバイト数"))? } else { image.shape.surface_desc(image.shape.bytes().ok_or(state("面のバイト数"))?) };
    put_words(ctx, API, out.get(), &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// テクスチャ `this` の面 `face` の `level` 段のオブジェクトを `out` へ書く。
///
/// # 契約
/// - 拒む: テクスチャでない、尽きた資源、書けない出力先なら `api` の `End`
/// - 後: 段のオブジェクトを書いて D3D_OK (同じ段はいつも同じ番地。テクスチャの参照が一つ増える)。無い面か段は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, u32, u32) -> Result<Reply, End>)]
fn hand(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, face: u32, level: u32, out: u32) -> Result<Reply, End> {
    let texture = ctx.dll().texture(api, this)?;
    let Some(index) = texture.mips().index(Subresource { face, level }) else {
        put_words(ctx, api, out, &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    };
    let volume = texture.layout == Layout::Volume;
    let object = if let Some(object) = texture.handed.get(&index) {
        *object
    } else {
        let level = Level { texture: this, index };
        let made = new_object(ctx, 0, None, if volume { Kind::Volume(level) } else { Kind::Level(level) })?;
        ctx.dll_mut().texture_mut(api, this)?.handed.insert(index, made);
        made
    };
    retain(ctx.dll_mut(), api, object)?;
    put_words(ctx, api, out, &[object])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DTexture8::GetSurfaceLevel — 立体の GetVolumeLevel も同じ。
///
/// # 契約
/// - 拒む: テクスチャでない、尽きた資源、書けない出力先なら `End`
/// - 後: 段の面を書いて D3D_OK。無い段は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_surface_level(ctx: &mut Ctx<'_, '_, D3d8>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture8::GetSurfaceLevel";
    hand(ctx, API, this.0, 0, level.0, out.get())
}

/// IDirect3DCubeTexture8::GetCubeMapSurface。
///
/// # 契約
/// - 拒む: テクスチャでない、尽きた資源、書けない出力先なら `End`
/// - 後: 面の段の面を書いて D3D_OK。無い面か段は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_cube_map_surface(ctx: &mut Ctx<'_, '_, D3d8>, (this, face, level, out): (ComObject, ValueType, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DCubeTexture8::GetCubeMapSurface";
    hand(ctx, API, this.0, face.0, level.0, out.get())
}
