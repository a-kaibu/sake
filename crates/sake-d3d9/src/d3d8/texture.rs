//! IDirect3DTexture8・IDirect3DCubeTexture8・IDirect3DVolumeTexture8: 作ること、段の形、段の Lock、書き換えた所。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 段の数 0 は 1x1 までの全ての段。作れない形はどれも D3DERR_INVALIDCALL で NULL を書く。
//! DEFAULT の動的でないテクスチャは Lock できない。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::win::args::{ComObject, D3dFormat, D3dPool, Flags, Index, Number, ValueType};
use sake_ordered::BTreeMap;

use super::adapter::creatable;
use super::image::{Area, Image, Lock, POOL_DEFAULT, POOL_MANAGED, POOL_SCRATCH, POOL_SYSTEMMEM, Place, Shape, Spot, Span, USAGE_RENDERTARGET, lock_spot, packing, put_words, read_span, unlock_spot};
use super::object::{Kind, Level, new_object, retain};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::Dirty;
use sake::win::state;

/// D3DUSAGE_DYNAMIC。
pub(super) const USAGE_DYNAMIC: u32 = 0x200;
/// 平らなテクスチャと立方体の一辺の限り (D3DCAPS8 の MaxTextureWidth)。
const EXTENT: u32 = 16384;
/// 立体のテクスチャの、測った一辺の限り。
const VOLUME_EXTENT: u32 = 2049;
/// 立方体の面の数。
const FACES: u32 = 6;

/// テクスチャの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Layout {
    /// 平ら。
    #[save(1)]
    Flat,
    /// 立方体。
    #[save(2)]
    Cube,
    /// 立体。
    #[save(3)]
    Volume,
}

impl Layout {
    /// 資源の種類 (D3DRESOURCETYPE)。
    ///
    /// # 契約
    /// - 後: 平らは 3、立体は 4、立方体は 5 @test(sake::guests d3d8init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (種類の番号を引くだけ)
    pub(super) const fn resource(self) -> u32 {
        match self {
            Layout::Flat => 3,
            Layout::Volume => 4,
            Layout::Cube => 5,
        }
    }
}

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

    /// 立方体の面 `face` の `level` 段の番号。
    ///
    /// # 契約
    /// - 拒む: 無い面か段なら `None`
    /// - 後: [`Self::images`] の番号 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    fn index(&self, face: u32, level: u32) -> Option<usize> {
        let faces = if self.layout == Layout::Cube { FACES } else { 1 };
        (face < faces && level < self.levels).then(|| host_len(face.saturating_mul(self.levels).saturating_add(level)))
    }

    /// 段 `index` の範囲 `span` を書き換えた所に足す。
    ///
    /// # 契約
    /// - 後: SYSTEMMEM のテクスチャの (立方体なら面ごとの) 初めの段なら、範囲の段の中の部分を足した。他は何も変えない @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8reset::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    #[flux_rs::spec(fn(&mut Self, usize, &Span))]
    pub(super) fn touch(&mut self, index: usize, span: &Span) {
        let Some(shape) = self.first().filter(|shape| shape.pool == POOL_SYSTEMMEM) else {
            return;
        };
        let levels = host_len(self.levels);
        for (face, dirty) in self.dirty.iter_mut().enumerate() {
            if let (true, Some(part)) = (face.saturating_mul(levels) == index, span.within(shape)) {
                dirty.add(shape.area(), part);
            }
        }
    }
}

/// 作るテクスチャの頼み。
#[derive(Clone, Copy, Debug)]
pub(super) struct Form {
    /// 種類。
    pub(super) layout: Layout,
    /// 段の数。0 は全て。
    pub(super) levels: u32,
    /// 初めの段の形。
    pub(super) shape: Shape,
}

impl Form {
    /// 作る段の数。
    ///
    /// # 契約
    /// - 拒む: 大きさが 0 か、段が多すぎるか、大きすぎる平らな形か、塊の境に合わない形なら `None`
    /// - 後: 頼んだ数。0 なら 1x1 までの数 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_level_counts)
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    pub(super) fn level_count(self) -> Option<u32> {
        let Shape { format, width, height, depth, .. } = self.shape;
        let longest = width.max(height).max(depth);
        let side = packing(format).map(|packing| packing.side).absent(Absent::NotFound, 1);
        let whole = width > 0 && height > 0 && depth > 0 && longest <= EXTENT && width.is_multiple_of(side) && height.is_multiple_of(side);
        let most = u32::BITS.saturating_sub(longest.leading_zeros());
        (whole && self.levels <= most).then_some(if self.levels == 0 { most } else { self.levels })
    }

    /// 使い道と置き場所と形式で作れるか。
    ///
    /// # 契約
    /// - 拒む: 測っていない組なら `api` の `End`
    /// - 後: 描く先は DEFAULT だけ、動的は MANAGED でなく、立体は描く先にならず、形式は CheckDeviceFormat の受けるもの。A2R10G10B10・A16B16G16R16・L16 と 110 から 116 の形式は、CheckDeviceFormat が受けても DEFAULT だけ。平らな SCRATCH は画素の並びのある形式の全て @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
    fn allowed(self, api: &'static str) -> Result<bool, End> {
        let Shape { format, usage, pool, width, height, depth, .. } = self.shape;
        let unmeasured = unsupported(api, D3d8Case::TextureShape);
        if self.layout == Layout::Volume && width.max(height).max(depth) > VOLUME_EXTENT {
            return Err(unmeasured);
        }
        let placed = match (usage, pool) {
            (0, POOL_DEFAULT..=POOL_SCRATCH) | (USAGE_DYNAMIC, POOL_DEFAULT | POOL_SYSTEMMEM) => true,
            (USAGE_RENDERTARGET, POOL_DEFAULT) => self.layout != Layout::Volume,
            (USAGE_RENDERTARGET | USAGE_DYNAMIC, POOL_SCRATCH) | (0x201, _) => return Err(unmeasured),
            _ => false,
        };
        let flat = self.layout == Layout::Flat;
        if matches!(format, 35 | 36 | 81 | 110..=116) && (flat || (placed, pool) == (true, POOL_MANAGED)) {
            return Ok(placed && pool == POOL_DEFAULT);
        }
        let known = creatable((usage & USAGE_RENDERTARGET, self.layout.resource()), format);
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

    /// 全ての段の形。
    ///
    /// # 契約
    /// - 後: 面ごとに、初めの段から辺を半分 (1 まで) にしていった `levels` 段の形 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    fn shapes(self, levels: u32) -> Vec<Shape> {
        let faces = if self.layout == Layout::Cube { FACES } else { 1 };
        let mut shapes = Vec::new();
        for _ in 0..faces {
            for level in 0..levels {
                let half = |side: u32| side.unbounded_shr(level).max(1);
                shapes.push(Shape { width: half(self.shape.width), height: half(self.shape.height), depth: half(self.shape.depth), ..self.shape });
            }
        }
        shapes
    }
}

/// 装置 `this` に、頼み `form` のテクスチャを作り、番地を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でない、測っていない形、尽きた資源、書けない出力先なら `api` の `End`
/// - 後: 参照 1 のテクスチャ (中身は 0) を書いて D3D_OK。作れない形は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — テクスチャを作った後で書けずに止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Form, u32) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, form: Form, out: u32) -> Result<Reply, End> {
    ctx.dll().device(api, this)?;
    let Some(levels) = form.level_count().filter(|_| form.shape.pool <= POOL_SCRATCH) else {
        put_words(ctx, api, out, &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    };
    if !form.allowed(api)? {
        put_words(ctx, api, out, &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    let (images, memory) = place_levels(ctx, form, levels)?;
    let faces = if form.layout == Layout::Cube { FACES } else { 1 };
    let dirty = (0..faces).map(|_| Dirty::all(form.shape.area())).collect();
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, Form, u32) -> Result<(Vec<Image>, Option<Va>), End>)]
fn place_levels(ctx: &mut Ctx<'_, '_, D3d8>, form: Form, levels: u32) -> Result<(Vec<Image>, Option<Va>), End> {
    let shapes = form.shapes(levels);
    let mut images = Vec::with_capacity(shapes.len());
    if (form.shape.pool, form.shape.usage & USAGE_DYNAMIC) == (POOL_DEFAULT, 0) {
        for shape in shapes {
            images.push(Image::hosted(shape)?);
        }
        return Ok((images, None));
    }
    let mut offsets = Vec::with_capacity(shapes.len());
    let mut total: u32 = 0;
    for shape in &shapes {
        offsets.push(total);
        total = total.checked_add(shape.bytes().ok_or(state("面のバイト数"))?).ok_or(state("テクスチャのバイト数"))?;
    }
    let base = ctx.surface_memory(total)?;
    for (shape, offset) in shapes.into_iter().zip(offsets) {
        images.push(Image::new(shape, Place::Guest(base.checked_add(offset).ok_or(state("テクスチャの段の番地"))?)));
    }
    Ok((images, Some(base)))
}

/// IDirect3DDevice8::CreateTexture。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない形、尽きた資源、書けない出力先なら `End`
/// - 後: 平らなテクスチャを書いて D3D_OK。作れない形は NULL を書いて INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_level_desc(ctx: &mut Ctx<'_, '_, D3d8>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture8::GetLevelDesc";
    let texture = ctx.dll().texture(API, this.0)?;
    let Some(image) = texture.index(0, level.0).and_then(|index| texture.images.get(index)) else {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, u32, u32) -> Result<Reply, End>)]
fn hand(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, face: u32, level: u32, out: u32) -> Result<Reply, End> {
    let texture = ctx.dll().texture(api, this)?;
    let Some(index) = texture.index(face, level) else {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_cube_map_surface(ctx: &mut Ctx<'_, '_, D3d8>, (this, face, level, out): (ComObject, ValueType, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DCubeTexture8::GetCubeMapSurface";
    hand(ctx, API, this.0, face.0, level.0, out.get())
}

/// IDirect3DTexture8::LockRect — 立体の LockBox も同じ。
///
/// # 契約
/// - 拒む: テクスチャでない、無い段 (実機は落ちる)、読めない引数、書けない出力先なら `End`
/// - 後: [`lock_spot`] の答え @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, level, out, part, flags): (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture8::LockRect";
    let index = ctx.dll().texture(API, this.0)?.index(0, level.0).ok_or(unsupported(API, D3d8Case::LevelIndex))?;
    Ok(Reply::Return(lock_spot(ctx, API, Lock { spot: Spot::Level(Level { texture: this.0, index }), out: out.get(), part: part.get(), flags: flags.0 })?))
}

/// IDirect3DTexture8::UnlockRect — 立体の UnlockBox も同じ。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段なら `End`
/// - 後: [`unlock_spot`] の答え @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn unlock_texture(ctx: &mut Ctx<'_, '_, D3d8>, (this, level): (ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture8::UnlockRect";
    let index = ctx.dll().texture(API, this.0)?.index(0, level.0).ok_or(unsupported(API, D3d8Case::LevelIndex))?;
    Ok(Reply::Return(unlock_spot(ctx.dll_mut(), API, Spot::Level(Level { texture: this.0, index }))?))
}

/// 立方体のテクスチャ `this` の、面 `face` の `level` 番目の段。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段 (実機は落ちる) なら `api` の `End`
/// - 後: 段の場所。無い面なら `None` @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn face_level(d3d: &D3d8, api: &'static str, this: u32, face: u32, level: u32) -> Result<Option<Spot>, End> {
    let texture = d3d.texture(api, this)?;
    if face >= FACES {
        return Ok(None);
    }
    let index = texture.index(face, level).ok_or(unsupported(api, D3d8Case::LevelIndex))?;
    Ok(Some(Spot::Level(Level { texture: this, index })))
}

/// IDirect3DCubeTexture8::LockRect。
///
/// # 契約
/// - 拒む: テクスチャでない、無い段、読めない引数、書けない出力先なら `End`
/// - 後: [`lock_spot`] の答え。無い面は何も書かず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_cube(ctx: &mut Ctx<'_, '_, D3d8>, (this, face, level, out, part, flags): (ComObject, ValueType, Index, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DCubeTexture8::LockRect";
    let Some(spot) = face_level(ctx.dll(), API, this.0, face.0, level.0)? else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    Ok(Reply::Return(lock_spot(ctx, API, Lock { spot, out: out.get(), part: part.get(), flags: flags.0 })?))
}

/// IDirect3DCubeTexture8::UnlockRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、無い段なら `End`
/// - 後: [`unlock_spot`] の答え。無い面は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Index)) -> Result<Reply, End>)]
pub(super) fn unlock_cube(ctx: &mut Ctx<'_, '_, D3d8>, (this, face, level): (ComObject, ValueType, Index)) -> Result<Reply, End> {
    const API: &str = "IDirect3DCubeTexture8::UnlockRect";
    let Some(spot) = face_level(ctx.dll(), API, this.0, face.0, level.0)? else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    Ok(Reply::Return(unlock_spot(ctx.dll_mut(), API, spot)?))
}

/// テクスチャ `this` の面 `face` の初めの段の `part` (RECT か D3DBOX、0 なら全体) を書き換えた所に足す。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めなければ `api` の `End`
/// - 後: 段の中の範囲なら足して D3D_OK。外へ出る範囲は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — テクスチャを引けずに止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, u32) -> Result<Reply, End>)]
fn add_dirty(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, face: u32, part: u32) -> Result<Reply, End> {
    let texture = ctx.dll().texture(api, this)?;
    let index = texture.index(face, 0).ok_or(unsupported(api, D3d8Case::LevelIndex))?;
    let (shape, volume) = (texture.first().ok_or(state("段の無いテクスチャ"))?, texture.layout == Layout::Volume);
    let span = read_span(ctx, api, part, shape, volume)?;
    if part != 0 && !span.fits(shape) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let texture = ctx.dll_mut().texture_mut(api, this)?;
    texture.touch(index, &span);
    if let Some(image) = texture.images.get_mut(index) {
        image.seen = None;
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DTexture8::AddDirtyRect — 立体の AddDirtyBox も同じ。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない引数なら `End`
/// - 後: 範囲を書き換えた所に足して D3D_OK。外へ出る範囲は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn add_dirty_rect(ctx: &mut Ctx<'_, '_, D3d8>, (this, part): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture8::AddDirtyRect";
    add_dirty(ctx, API, this.0, 0, part.get())
}

/// IDirect3DCubeTexture8::AddDirtyRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、読めない引数なら `End`
/// - 後: 範囲を足して D3D_OK。無い面か外へ出る範囲は INVALIDCALL @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn add_dirty_cube(ctx: &mut Ctx<'_, '_, D3d8>, (this, face, part): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DCubeTexture8::AddDirtyRect";
    ctx.dll().texture(API, this.0)?;
    if face.0 >= FACES {
        return Ok(Reply::Return(INVALIDCALL));
    }
    add_dirty(ctx, API, this.0, face.0, part.get())
}

/// IDirect3DBaseTexture8::SetLOD。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 前の番号。MANAGED なら番号 (終わりの段まで) を据え、他はいつも 0 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn set_lod(ctx: &mut Ctx<'_, '_, D3d8>, (this, lod): (ComObject, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DBaseTexture8::SetLOD";
    let texture = ctx.dll_mut().texture_mut(API, this.0)?;
    let managed = texture.first().is_some_and(|shape| shape.pool == POOL_MANAGED);
    let last = texture.levels.saturating_sub(1);
    Ok(Reply::Return(if managed { std::mem::replace(&mut texture.lod, lod.0.min(last)) } else { 0 }))
}

/// IDirect3DBaseTexture8::GetLOD。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 据えた番号 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_lod(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DBaseTexture8::GetLOD";
    Ok(Reply::Return(ctx.dll().texture(API, this.0)?.lod))
}
