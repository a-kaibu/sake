//! IDirect3DTexture9 と IDirect3DCubeTexture9 の中身: 作ること、段の形、段の面、Lock。
//!
//! 実機 (guest/d3d9init.golden): 大きさ 0・16384 より大きい一辺・段の多すぎる数・使えない形式・MANAGED の動的なテクスチャ・DEFAULT で
//! ないか動的な描く先のテクスチャは D3DERR_INVALIDCALL で出力先に NULL を書く。段の数 0 は 1x1 までの全ての段。画素は 0 で始まる。
//!
//! 実機 (guest/d3d9cube.golden): 立方体は六つの面がそれぞれ全ての段を持ち、面ごとの領域を 32 バイトの倍数に揃えて順に並べる。形式 0 と、深度の
//! 使い道と、六つの面が 32 ビットに収まらない大きさも INVALIDCALL。

use sake_save::Save;
use sake::win::args::{ComObject, D3dFormat, D3dPool, Flags, Index, Number};
use std::rc::Rc;

use sake_d3d9_core::d3d9::bits::{A8R8G8B8, X8R8G8B8, full_chain, level_size};
use super::object::counts::retain;
use super::device::USAGE_RENDERTARGET;
use super::image::{Extent, Image, POOL_DEFAULT, POOL_MANAGED, POOL_SCRATCH, POOL_SYSTEMMEM, Pixels, Shape, Spot, lock_image, put_or_raise, put_words, unlock_image};
use super::object::{Kind, Surface, VolumeLevel, give_child, new_object};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::Dirty;
use sake_d3d9_core::d3d9::surface::Cuboid;
use sake_raster::geom::Rect;
use sake::win::state;

#[cfg(test)]
mod tests;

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
/// D3DRTYPE_CUBETEXTURE。
const TYPE_CUBE: u32 = 5;
/// D3DUSAGE_DEPTHSTENCIL。
const USAGE_DEPTH: u32 = 2;
/// D3DRTYPE_VOLUMETEXTURE。
const TYPE_VOLUME: u32 = 4;
/// D3DFMT_D16。
const D16: u32 = 80;
/// 立方体の面の領域の境。
const FACE_ALIGN: u32 = 32;

/// テクスチャの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Form {
    /// IDirect3DTexture9。
    #[save(1)]
    Flat,
    /// IDirect3DCubeTexture9。
    #[save(2)]
    Cube,
    /// IDirect3DVolumeTexture9。
    #[save(3)]
    Volume,
}

impl Form {
    /// 面の数。
    ///
    /// # 契約
    /// - 後: 立方体なら 6、他は 1 @kani(d3d9_cube_places)
    #[flux_rs::spec(fn(Self) -> u32{v: v == 1 || v == 6})]
    pub(super) const fn faces(self) -> u32 {
        match self {
            Form::Flat | Form::Volume => 1,
            Form::Cube => 6,
        }
    }
}

/// テクスチャの中の段の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    /// 面の番号 (D3DCUBEMAP_FACES。立方体でなければ 0)。
    pub(super) face: usize,
    /// 段の番号 (0 が最も大きい)。
    pub(super) level: usize,
}

impl Place {
    /// 初めの面の一番大きい段。
    pub(super) const FIRST: Place = Place { face: 0, level: 0 };

    /// ゲストの渡した面と段の番号の場所。
    ///
    /// # 契約
    /// - 後: 同じ番号の場所 @kani(d3d9_cube_places)
    ///
    /// 篩型で絞らない: 番号はどの値でも (在るかは表を引いて確かめる)
    #[flux_rs::spec(fn(u32, u32) -> Self)]
    pub(super) fn of(face: u32, level: u32) -> Self {
        Place { face: host_len(face), level: host_len(level) }
    }
}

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

/// IDirect3DTexture9 か IDirect3DCubeTexture9 の状態。
#[derive(Debug, Save)]
pub(super) struct Texture {
    /// 装置のオブジェクト。
    #[save(1)]
    pub(super) device: u32,
    /// ゲストのメモリに置いた全ての段の領域の先頭。
    #[save(2)]
    pub(super) memory: Option<Va>,
    /// 段。面の順に、面の中では大きい順に並べる。
    #[save(3)]
    levels: Vec<Level>,
    /// 初めの面の一番大きい段の、最後の UpdateTexture か、MANAGED なら最後の描画から書き換えた所。
    #[save(4)]
    dirty: Dirty<Rect<u32>>,
    /// 使う一番細かい段 (SetLOD)。
    #[save(5)]
    pub(super) lod: u32,
    /// 段を自動で作るときの取り方 (D3DTEXTUREFILTERTYPE)。
    #[save(6)]
    pub(super) filter: u32,
    /// 装置が標本する、MANAGED のテクスチャの一番大きい段の写し ([`super::update::refresh`] が描く前に合わせる)。他は空。
    #[save(7)]
    pub(super) shown: Rc<Vec<u8>>,
    /// 形。
    #[save(8, absent = Form::Flat)]
    pub(super) form: Form,
    /// 初めの面の後の面の、[`Self::dirty`] と同じ記録。
    #[save(9, absent = Vec::new())]
    sides: Vec<Dirty<Rect<u32>>>,
    /// 立体のテクスチャの、一番大きい段の書き換えた所。他の形は空。
    #[save(10, absent = Dirty::none())]
    boxes: Dirty<Cuboid>,
}

impl Texture {
    /// 装置と画素の領域 `(device, memory)` の、求め `request` の全ての段 `images` を面の順に持つテクスチャ。
    ///
    /// # 契約
    /// - 前: `images` は、求めの形の面ごとに同じ数の段 @caller
    /// - 後: 全ての面の一番大きい段は、全体が書き換えた所 @test(only_the_soiled_face_is_written) @test(sake::guests d3d9cube::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (覚えるだけ)
    fn new((device, memory): (u32, Option<Va>), Request { form, shape, .. }: Request, images: Vec<Image>) -> Self {
        let whole = || Dirty::all(shape.bounds());
        let levels = images.into_iter().map(|image| Level { image, surface: None }).collect();
        let boxes = if form == Form::Volume { Dirty::all(shape.whole()) } else { Dirty::none() };
        Texture { device, memory, levels, dirty: whole(), lod: 0, filter: LINEAR, shown: Rc::default(), form, sides: (1..form.faces()).map(|_| whole()).collect(), boxes }
    }

    /// 場所 `place` の段の、[`Self::levels`] の中の番号。
    ///
    /// # 契約
    /// - 拒む: 面か段が無ければ `None`
    /// - 後: 段の番号 @test(sake::guests d3d9cube::the_default_host_matches_windows)
    fn index(&self, place: Place) -> Option<usize> {
        let each = self.levels.len().checked_div(host_len(self.form.faces()))?;
        let index = place.face.checked_mul(each)?.checked_add(place.level)?;
        (place.level < each && index < self.levels.len()).then_some(index)
    }

    /// 場所 `place` の段。面か段が無ければ `None`。
    fn level(&self, place: Place) -> Option<&Level> {
        self.levels.get(self.index(place)?)
    }

    /// 場所 `place` の段の中身。
    pub(super) fn image(&self, place: Place) -> Option<&Image> {
        self.level(place).map(|level| &level.image)
    }

    /// [`Texture::image`] の書き換えられる形。
    #[flux_rs::spec(fn(&mut Self, Place) -> Option<&mut Image>)]
    pub(super) fn image_mut(&mut self, place: Place) -> Option<&mut Image> {
        let index = self.index(place)?;
        self.levels.get_mut(index).map(|level| &mut level.image)
    }

    /// 一番大きい段から順の、一つの面の段の形。どの面も同じ。
    pub(super) fn shapes(&self) -> Vec<Shape> {
        (0..).map_while(|level| self.image(Place { face: 0, level })).map(|image| image.shape).collect()
    }

    /// 面 `face` の一番大きい段の矩形 `part` を汚す。
    ///
    /// # 契約
    /// - 拒む: 面か段が無ければ `None`
    /// - 後: `part` が面 `face` の書き換えた所に加わり、他の面は変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と座標はどの値でも (無ければ None。座標は覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, usize, Rect<u32>) -> Option<()>)]
    pub(super) fn soil(&mut self, face: usize, part: Rect<u32>) -> Option<()> {
        let bounds = self.image(Place::FIRST)?.shape.bounds();
        let kept = std::iter::once(&mut self.dirty).chain(&mut self.sides).nth(face)?;
        kept.add(bounds, part);
        Some(())
    }

    /// 全ての面の書き換えた所を取り出して、記録を空にする。
    ///
    /// # 契約
    /// - 後: 面の番号と矩形の、面の順の組。記録に書き換えた所は無い @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 座標はどの値でも (返すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Vec<(usize, Rect<u32>)>)]
    pub(super) fn take_dirty(&mut self) -> Vec<(usize, Rect<u32>)> {
        std::iter::once(&mut self.dirty).chain(&mut self.sides).zip(0..).flat_map(|(kept, face)| kept.take().into_iter().map(move |part| (face, part))).collect()
    }

    /// 書き換えた所。[`Texture::take_dirty`] の返すものと同じで、記録は変えない。
    pub(super) fn dirty(&self) -> Vec<(usize, Rect<u32>)> {
        std::iter::once(&self.dirty).chain(&self.sides).zip(0..).flat_map(|(kept, face)| kept.parts().iter().map(move |part| (face, *part))).collect()
    }

    /// 立体の一番大きい段の直方体 `part` を汚す。
    ///
    /// # 契約
    /// - 拒む: 段が無ければ `None`
    /// - 後: `part` が書き換えた所に加わる @test(sake::guests d3d9volume::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 座標はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Cuboid) -> Option<()>)]
    pub(super) fn soil_box(&mut self, part: Cuboid) -> Option<()> {
        let bounds = self.image(Place::FIRST)?.shape.whole();
        self.boxes.add(bounds, part);
        Some(())
    }

    /// 立体の書き換えた所を取り出して、記録を空にする。
    ///
    /// # 契約
    /// - 後: 足した順の直方体。記録に書き換えた所は無い @test(sake::guests d3d9volume::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self) -> Vec<Cuboid>)]
    pub(super) fn take_boxes(&mut self) -> Vec<Cuboid> {
        self.boxes.take()
    }

    /// 全ての面の全ての段の中身。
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

    /// 作った段の面のオブジェクト。
    pub(super) fn surfaces(&self) -> Vec<u32> {
        self.levels.iter().filter_map(|level| level.surface).collect()
    }
}

/// CreateTexture と CreateCubeTexture の引数の形。
#[derive(Clone, Copy, Debug)]
pub(super) struct Request {
    /// テクスチャの形。
    pub(super) form: Form,
    /// 最も大きい段の形。
    pub(super) shape: Shape,
    /// 求めた段の数 (0 は全て)。
    pub(super) levels: u32,
}

/// 作る段の形。拒む引数なら `None`。
///
/// # 契約
/// - 拒む: 測っていない使い道・置き場所・形式なら `api` の `End`
/// - 後: 拒む引数 (冒頭の一覧) なら `None`、他は大きい順の全ての段の形 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (測っていない値は拒む)
#[flux_rs::spec(fn(&str, Request) -> Result<Option<Vec<Shape>>, End>)]
fn planned(api: &'static str, request: Request) -> Result<Option<Vec<Shape>>, End> {
    let shape = request.shape;
    let chain = full_chain(shape.width, shape.height).max(full_chain(shape.depth, 1));
    let sized = [shape.width, shape.height, shape.depth].iter().all(|edge| (1..=LARGEST).contains(edge));
    let refused = matches!((shape.usage, shape.pool), (USAGE_DYNAMIC, POOL_MANAGED) | (USAGE_RENDERTARGET, POOL_MANAGED | POOL_SYSTEMMEM) | (DYNAMIC_TARGET, POOL_DEFAULT));
    // 自動で作る段は見えず、一段だけのテクスチャになる。
    let auto = shape.usage & USAGE_AUTOGEN != 0;
    let most = if auto { 1 } else { chain };
    if !sized || request.levels > most || refused {
        return Ok(None);
    }
    let cube_refused = shape.format == 0 || shape.usage & USAGE_DEPTH != 0 || shape.pool > POOL_SCRATCH || shape.bytes()?.checked_mul(Form::Cube.faces()).is_none();
    if request.form == Form::Cube && cube_refused {
        return Ok(None);
    }
    // 立体のテクスチャは、動的でない使い道を持たず、深度の形式と SCRATCH の後の置き場所も持たない (guest/d3d9volume.golden)。
    let volume_refused = shape.format == 0 || shape.format == D16 || !matches!(shape.usage, 0 | USAGE_DYNAMIC) || shape.pool > POOL_SCRATCH;
    if request.form == Form::Volume && volume_refused {
        return Ok(None);
    }
    let scratch = request.form == Form::Volume && (shape.usage, shape.pool) == (0, POOL_SCRATCH);
    if !scratch && !matches!((shape.usage, shape.pool), (0, POOL_DEFAULT | POOL_MANAGED | POOL_SYSTEMMEM) | (USAGE_DYNAMIC | USAGE_RENDERTARGET | AUTOGEN_TARGET, POOL_DEFAULT) | (USAGE_DYNAMIC, POOL_SYSTEMMEM) | (USAGE_AUTOGEN, POOL_DEFAULT | POOL_MANAGED)) {
        return Err(unsupported(api, D3d9Case::TextureUsage));
    }
    match super::adapter::texture_format(shape.format) {
        None => return Err(unsupported(api, D3d9Case::UnmeasuredCheck)),
        Some(false) => return Ok(None),
        Some(true) => {}
    }
    // DXT の一番大きい段は、幅も高さも塊の一辺の倍数 (guest/d3d9format.golden)。
    let (side, _) = shape.cell();
    if !shape.width.is_multiple_of(side) || !shape.height.is_multiple_of(side) {
        return Ok(None);
    }
    if !matches!(shape.format, A8R8G8B8 | X8R8G8B8) && shape.converted().is_none() {
        return Err(unsupported(api, D3d9Case::TextureFormat));
    }
    if shape.converted().is_some() && shape.usage & USAGE_RENDERTARGET != 0 {
        return Err(unsupported(api, D3d9Case::TextureUsage));
    }
    let levels = if request.levels == 0 { most } else { request.levels };
    Ok(Some((0..levels).map(|level| Shape { width: level_size(shape.width, level), height: level_size(shape.height, level), depth: level_size(shape.depth, level), ..shape }).collect()))
}

/// 一つの領域に置く全ての段の、領域の先頭からのバイト数と、領域のバイト数。
///
/// # 契約
/// - 拒む: 領域が 32 ビットに収まらなければ `None`
/// - 後: 面の順の段の始まり。面の中では大きい順に詰め、面の始まりは [`FACE_ALIGN`] の倍数 @test(levels_fill_their_faces_in_order) @test(sake::guests d3d9cube::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
fn starts(form: Form, sizes: &[u32]) -> Option<(Vec<u32>, u32)> {
    let mut starts = Vec::new();
    let mut end = 0u32;
    for _ in 0..form.faces() {
        for size in sizes {
            starts.push(end);
            end = end.checked_add(*size)?;
        }
        end = end.checked_next_multiple_of(FACE_ALIGN)?;
    }
    Some((starts, end))
}

/// 形 `form` の全ての面の段の中身を、面の順に作る。Lock できるテクスチャは一つの領域に [`starts`] の通りに置く。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットに収まらないか、領域を確保できなければ `End`
/// - 後: 領域の先頭 (Lock できないなら `None`) と、画素の全て 0 の、面の順の段 @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を確保する途中で止まる
///
/// 篩型で絞らない: 形はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, Form, &[Shape]) -> Result<(Option<Va>, Vec<Image>), End>)]
fn build_levels(ctx: &mut Ctx<'_, '_, D3d9>, form: Form, shapes: &[Shape]) -> Result<(Option<Va>, Vec<Image>), End> {
    let all = (0..form.faces()).flat_map(|_| shapes);
    // 立体の段は、Lock できなくても UpdateTexture が写す先なので、ゲストのメモリに置く。
    let hidden = form != Form::Volume && shapes.iter().any(|shape| matches!((shape.usage, shape.pool), (0 | USAGE_RENDERTARGET | USAGE_AUTOGEN | AUTOGEN_TARGET, POOL_DEFAULT)));
    if hidden {
        return Ok((None, all.map(|shape| Image::hosted(*shape)).collect::<Result<_, End>>()?));
    }
    let sizes = shapes.iter().map(|shape| shape.bytes()).collect::<Result<Vec<_>, End>>()?;
    let (starts, size) = starts(form, &sizes).ok_or(state("テクスチャの全ての段のバイト数"))?;
    let base = ctx.surface_memory(size)?;
    let placed = |(shape, start): (&Shape, u32)| {
        let at = base.get().checked_add(start).ok_or(state("テクスチャの段の番地"))?;
        Ok(Image::new(*shape, Pixels::Guest(Va::new(at))))
    };
    Ok((Some(base), all.zip(starts).map(placed).collect::<Result<_, End>>()?))
}

/// 形 `form` のテクスチャを作り、`out` に書く。CreateTexture と CreateCubeTexture の本体。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない使い道か形式、書けない出力先、尽きた資源なら `api` の `End`
/// - 後: 拒む引数なら INVALIDCALL と NULL、他は参照 1 の新しいテクスチャ @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (測っていない値は拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Request, [u32; 2]) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, request: Request, [out, shared]: [u32; 2]) -> Result<Reply, End> {
    ctx.dll().device(api, this)?;
    if shared != 0 {
        return Err(unsupported(api, D3d9Case::SharedHandle));
    }
    let Some(shapes) = planned(api, request)? else {
        put_words(ctx, api, out, &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    };
    let (memory, levels) = build_levels(ctx, request.form, &shapes)?;
    give_child(ctx, api, this, Kind::Texture(Texture::new((this, memory), request, levels)), out)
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
    let shape = Shape { format: format.0, usage: usage.0, pool: pool.0, width: width.0, height: height.0, depth: 1 };
    create(ctx, "IDirect3DDevice9::CreateTexture", this.0, Request { form: Form::Flat, shape, levels: levels.0 }, [out.get(), shared.get()])
}

/// IDirect3DDevice9::CreateCubeTexture。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、測っていない使い道か形式、書けない出力先、尽きた資源なら `End`
/// - 後: 拒む引数なら INVALIDCALL と NULL、他は参照 1 の新しい立方体のテクスチャ @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_cube_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, edge, levels, usage, format, pool, out, shared): (ComObject, Number, Number, Flags, D3dFormat, D3dPool, Va, Va)) -> Result<Reply, End> {
    let shape = Shape { format: format.0, usage: usage.0, pool: pool.0, width: edge.0, height: edge.0, depth: 1 };
    create(ctx, "IDirect3DDevice9::CreateCubeTexture", this.0, Request { form: Form::Cube, shape, levels: levels.0 }, [out.get(), shared.get()])
}

/// IDirect3DResource9::GetType — テクスチャの D3DRESOURCETYPE。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 形の D3DRESOURCETYPE @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows) @test(sake::guests d3d9volume::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn texture_type(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(match ctx.dll().texture("IDirect3DBaseTexture9::GetType", this.0)?.form {
        Form::Flat => TYPE_TEXTURE,
        Form::Cube => TYPE_CUBE,
        Form::Volume => TYPE_VOLUME,
    }))
}

/// IDirect3DBaseTexture9::GetLevelCount。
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
    let levels = ctx.dll().texture("IDirect3DBaseTexture9::GetLevelCount", this.0)?.shapes().len();
    Ok(Reply::Return(u32::try_from(levels).map_err(|_| state("テクスチャの段の数"))?))
}

/// IDirect3DTexture9::GetLevelDesc と IDirect3DCubeTexture9::GetLevelDesc。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 段が無ければ INVALIDCALL で何も書かず、在れば D3DSURFACE_DESC。書けない出力先ならアクセス違反の例外 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_level_desc(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture9::GetLevelDesc";
    let texture = ctx.dll().texture(API, this.0)?;
    let (form, image) = (texture.form, texture.image(Place::of(0, level.0)));
    let Some(image) = image else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let written = match form {
        Form::Flat | Form::Cube => {
            let desc = image.desc();
            put_or_raise(ctx, out.get(), &desc)?
        }
        Form::Volume => {
            let desc = image.shape.volume_desc();
            put_or_raise(ctx, out.get(), &desc)?
        }
    };
    Ok(written.err().unwrap_or(Reply::Return(D3D_OK)))
}

/// 場所 `place` の段の面を `out` に書く。同じ段はいつも同じ面で、面の参照はテクスチャの参照。
///
/// # 契約
/// - 拒む: テクスチャでないか、尽きた資源なら `api` の `End`
/// - 後: 面か段が無ければ NULL を書いて INVALIDCALL、在ればその段の面を書き、テクスチャの参照が一つ増える。書けない出力先なら何も変えずアクセス違反の例外 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で止まる
///
/// 篩型で絞らない: 番地と番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Place, u32) -> Result<Reply, End>)]
pub(super) fn give_level(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, place: Place, out: u32) -> Result<Reply, End> {
    let known = ctx.dll().texture(api, this)?.level(place).map(|level| level.surface);
    if let Err(raised) = put_or_raise(ctx, out, &[0])? {
        return Ok(raised);
    }
    let Some(known) = known else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let surface = if let Some(surface) = known {
        surface
    } else {
        let kind = match ctx.dll().texture(api, this)?.form {
            Form::Flat | Form::Cube => Kind::Surface(Surface::Level { texture: this, level: place.level, face: place.face }),
            Form::Volume => Kind::Volume(VolumeLevel { texture: this, level: place.level }),
        };
        let made = new_object(ctx, 0, kind)?;
        let texture = ctx.dll_mut().texture_mut(api, this)?;
        if let Some(level) = texture.index(place).and_then(|index| texture.levels.get_mut(index)) {
            level.surface = Some(made);
        }
        made
    };
    retain(ctx.dll_mut(), api, surface)?;
    put_words(ctx, api, out, &[surface])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DTexture9::GetSurfaceLevel。
///
/// # 契約
/// - 拒む: テクスチャでないか、尽きた資源なら `End`
/// - 後: 段 `level` の [`give_level`] @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_surface_level(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    give_level(ctx, "IDirect3DTexture9::GetSurfaceLevel", this.0, Place::of(0, level.0), out.get())
}

/// テクスチャ `this` の場所 `place` の段の Lock。規則は [`lock_image`]。
///
/// # 契約
/// - 拒む: テクスチャでないか、[`lock_image`] が拒めば `api` の `End`
/// - 後: 面か段が無ければ INVALIDCALL、在ればその段の [`lock_image`] @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Place, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn lock_level(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, place: Place, (out, rect, flags): (u32, u32, u32)) -> Result<Reply, End> {
    match ctx.dll().texture(api, this)?.level(place) {
        Some(_) => lock_image(ctx, api, Spot::Level(this, place), out, rect, flags),
        None => Ok(Reply::Return(INVALIDCALL)),
    }
}

/// テクスチャ `this` の場所 `place` の段の Lock を解く。
///
/// # 契約
/// - 拒む: テクスチャでなければ `api` の `End`
/// - 後: 面か段が無ければ INVALIDCALL、在れば段は Lock していない @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地と番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Place) -> Result<Reply, End>)]
pub(super) fn unlock_level(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, place: Place) -> Result<Reply, End> {
    match ctx.dll().texture(api, this)?.level(place) {
        Some(_) => Ok(Reply::Return(unlock_image(ctx.dll_mut(), api, Spot::Level(this, place))?)),
        None => Ok(Reply::Return(INVALIDCALL)),
    }
}

/// IDirect3DTexture9::LockRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、[`lock_image`] が拒めば `End`
/// - 後: 段 `level` の [`lock_level`] @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out, rect, flags): (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End> {
    lock_level(ctx, "IDirect3DTexture9::LockRect", this.0, Place::of(0, level.0), (out.get(), rect.get(), flags.0))
}

/// IDirect3DTexture9::UnlockRect。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 段 `level` の [`unlock_level`] @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn unlock_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, level): (ComObject, Index)) -> Result<Reply, End> {
    unlock_level(ctx, "IDirect3DTexture9::UnlockRect", this.0, Place::of(0, level.0))
}
