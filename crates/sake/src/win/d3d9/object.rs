//! Direct3D 9 のオブジェクトの種類と、番地から引くことと、参照の数。
//!
//! 実機 (guest/d3d9init.golden) の参照の数え方:
//! - 装置は作った IDirect3D9 の参照を一つ、資源・頂点の宣言・状態のブロックは装置の参照を一つずつ持つ。
//! - 裏の面と自動の深度の面は装置が持ち、見せる参照は 0 から始まる。0 から 1 になると装置の参照を一つ取り、0 に戻ると返す。
//! - テクスチャの段の面の参照は、テクスチャの参照そのもの。

use kome::Resource;

use super::D3d9;
use super::device::Device;
use super::image::Image;
use super::texture::Texture;
use super::validator::Validator;
use super::vtables;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::ole32::com::Interface;
use crate::win::state;

#[cfg(kani)]
mod proofs;

/// 一つのオブジェクト。
#[derive(Debug)]
pub(super) struct Object {
    /// 見せる参照の数。
    refs: u32,
    /// 種類と状態。
    kind: Kind,
}

/// 面の持ち主と中身。
#[derive(Debug)]
pub(super) enum Surface {
    /// テクスチャ `texture` の `level` 段 (中身はテクスチャが持つ)。
    Level {
        /// テクスチャのオブジェクト。
        texture: u32,
        /// 段の番号。
        level: usize,
    },
    /// 装置と共に作られて共に消える面 (裏の面と自動の深度の面)。
    Implicit {
        /// 装置のオブジェクト。
        device: u32,
        /// 中身。
        image: Image,
    },
    /// ゲストが作った面。
    Own {
        /// 装置のオブジェクト。
        device: u32,
        /// 中身。
        image: Image,
    },
}

/// IDirect3DVertexBuffer9 の状態。
#[derive(Debug)]
pub(super) struct VertexBuffer {
    /// 装置のオブジェクト。
    pub(super) device: u32,
    /// バイト数。
    pub(super) length: u32,
    /// 使い道 (D3DUSAGE_*)。
    pub(super) usage: u32,
    /// 頂点の形。
    pub(super) fvf: u32,
    /// 置き場所 (D3DPOOL)。
    pub(super) pool: u32,
    /// 中身の先頭。
    pub(super) base: Va,
}

/// オブジェクトの種類。
#[derive(Debug)]
pub(super) enum Kind {
    /// IDirect3D9。
    Factory,
    /// IDirect3DDevice9。
    Device(Box<Device>),
    /// IDirect3DSurface9。
    Surface(Surface),
    /// IDirect3DTexture9。
    Texture(Texture),
    /// IDirect3DVertexBuffer9。
    VertexBuffer(VertexBuffer),
    /// IDirect3DVertexDeclaration9。
    Declaration {
        /// 装置のオブジェクト。
        device: u32,
    },
    /// IDirect3DShaderValidator9。
    Validator(Box<Validator>),
    /// IDirect3DStateBlock9。
    StateBlock {
        /// 装置のオブジェクト。
        device: u32,
    },
}

impl Kind {
    /// この種類のオブジェクトの関数の表。作る所は表を選ばず、種類がただ一つに決める。
    ///
    /// # 契約
    /// - 後: 種類のインターフェイスの表 @kani(d3d9_kind_interfaces) @test(sake::guests d3d9init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> &Interface)]
    pub(super) const fn interface(&self) -> &'static Interface {
        match self {
            Kind::Factory => &vtables::IDIRECT3D9,
            Kind::Device(_) => &vtables::IDIRECT3DDEVICE9,
            Kind::Surface(_) => &vtables::IDIRECT3DSURFACE9,
            Kind::Texture(_) => &vtables::IDIRECT3DTEXTURE9,
            Kind::VertexBuffer(_) => &vtables::IDIRECT3DVERTEXBUFFER9,
            Kind::Declaration { .. } => &vtables::IDIRECT3DVERTEXDECLARATION9,
            Kind::Validator(_) => &vtables::IDIRECT3DSHADERVALIDATOR9,
            Kind::StateBlock { .. } => &vtables::IDIRECT3DSTATEBLOCK9,
        }
    }
}

impl Object {
    /// 参照を一つ増やし、増やした後の数を返す。
    ///
    /// # 契約
    /// - 拒む: 数があふれれば `None`
    /// - 後: 一つ増えた数 @kani(d3d9_reference_counts)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 増やした後の数は 0 でないどの値もありうる
    #[flux_rs::spec(fn(&mut Self) -> Option<u32>)]
    fn raise(&mut self) -> Option<u32> {
        self.refs = self.refs.checked_add(1)?;
        Some(self.refs)
    }

    /// 参照を一つ減らし、次にすることを返す。
    ///
    /// # 契約
    /// - 後: 段の面は何も変えず、他は参照を一つ減らす (0 は 0 のまま) @kani(d3d9_reference_counts)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self) -> Lowered)]
    const fn lower(&mut self) -> Lowered {
        if let Kind::Surface(Surface::Level { texture, .. }) = &self.kind {
            return Lowered::Shared { texture: *texture };
        }
        self.refs = self.refs.saturating_sub(1);
        match (&self.kind, self.refs) {
            (Kind::Surface(Surface::Implicit { device, .. }), 0) => Lowered::Hidden { device: *device },
            (_, 0) => Lowered::Gone,
            (_, refs) => Lowered::Left(refs),
        }
    }
}

impl D3d9 {
    /// 作った区画 `addr` を、見せる参照 `refs` のオブジェクトとして覚える。
    ///
    /// # 契約
    /// - 前: `addr` は作ったばかりの区画 @caller
    /// - 後: `addr` のオブジェクトは参照 `refs` の `kind`
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地と数はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Kind))]
    pub(super) fn adopt(&mut self, addr: u32, refs: u32, kind: Kind) {
        self.objects.insert(addr, Object { refs, kind });
    }

    /// 番地 `this` のオブジェクトの種類と状態。
    ///
    /// # 契約
    /// - 拒む: Direct3D 9 のオブジェクトでなければ `End`
    /// - 後: そのオブジェクトの状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Kind, End>)]
    fn kind(&self, api: &'static str, this: u32) -> Result<&Kind, End> {
        self.objects.get(&this).map(|object| &object.kind).ok_or(unsupported(api, D3d9Case::NotDirect3dObject))
    }

    /// [`D3d9::kind`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: Direct3D 9 のオブジェクトでなければ `End`
    /// - 後: そのオブジェクトの状態 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Kind, End>)]
    fn kind_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Kind, End> {
        self.objects.get_mut(&this).map(|object| &mut object.kind).ok_or(unsupported(api, D3d9Case::NotDirect3dObject))
    }

    /// `this` が IDirect3D9 であることを確かめる。
    ///
    /// # 契約
    /// - 拒む: IDirect3D9 でなければ `End`
    /// - 後: IDirect3D9 のオブジェクト
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<(), End>)]
    pub(super) fn factory(&self, api: &'static str, this: u32) -> Result<(), End> {
        if matches!(self.kind(api, this)?, Kind::Factory) { Ok(()) } else { Err(unsupported(api, D3d9Case::NotFactory)) }
    }

    /// 装置 `this` の状態。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice9 でなければ `End`
    /// - 後: 装置の状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Device, End>)]
    pub(super) fn device(&self, api: &'static str, this: u32) -> Result<&Device, End> {
        let Kind::Device(device) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotDevice));
        };
        Ok(device)
    }

    /// [`D3d9::device`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice9 でなければ `End`
    /// - 後: 装置の状態 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Device, End>)]
    pub(super) fn device_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Device, End> {
        let Kind::Device(device) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotDevice));
        };
        Ok(device)
    }

    /// テクスチャ `this` の状態。
    ///
    /// # 契約
    /// - 拒む: IDirect3DTexture9 でなければ `End`
    /// - 後: テクスチャの状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Texture, End>)]
    pub(super) fn texture(&self, api: &'static str, this: u32) -> Result<&Texture, End> {
        let Kind::Texture(texture) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotTexture));
        };
        Ok(texture)
    }

    /// [`D3d9::texture`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: IDirect3DTexture9 でなければ `End`
    /// - 後: テクスチャの状態 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Texture, End>)]
    pub(super) fn texture_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Texture, End> {
        let Kind::Texture(texture) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotTexture));
        };
        Ok(texture)
    }

    /// 頂点バッファ `this` の状態。
    ///
    /// # 契約
    /// - 拒む: IDirect3DVertexBuffer9 でなければ `End`
    /// - 後: 頂点バッファの状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&VertexBuffer, End>)]
    pub(super) fn vertex_buffer(&self, api: &'static str, this: u32) -> Result<&VertexBuffer, End> {
        let Kind::VertexBuffer(buffer) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotVertexBuffer));
        };
        Ok(buffer)
    }

    /// 検査 `this` の書き換えられる状態。
    ///
    /// # 契約
    /// - 拒む: IDirect3DShaderValidator9 でなければ `End`
    /// - 後: 検査の状態 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Validator, End>)]
    pub(super) fn validator_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Validator, End> {
        let Kind::Validator(validator) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotValidator));
        };
        Ok(validator)
    }

    /// 面 `this` の中身。テクスチャの段の面はテクスチャの段の中身。
    ///
    /// # 契約
    /// - 拒む: IDirect3DSurface9 でなければ `End`
    /// - 後: 面の形と画素
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Image, End>)]
    pub(super) fn image(&self, api: &'static str, this: u32) -> Result<&Image, End> {
        let Kind::Surface(surface) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotSurface));
        };
        match surface {
            Surface::Implicit { image, .. } | Surface::Own { image, .. } => Ok(image),
            Surface::Level { texture, level } => self.texture(api, *texture)?.image(*level).ok_or(state("面の指すテクスチャの段が無い")),
        }
    }

    /// [`D3d9::image`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: IDirect3DSurface9 でなければ `End`
    /// - 後: 面の形と画素 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Image, End>)]
    pub(super) fn image_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Image, End> {
        if let Kind::Surface(Surface::Level { texture, level }) = self.kind(api, this)? {
            let (texture, level) = (*texture, *level);
            return self.texture_mut(api, texture)?.image_mut(level).ok_or(state("面の指すテクスチャの段が無い"));
        }
        let Kind::Surface(Surface::Implicit { image, .. } | Surface::Own { image, .. }) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotSurface));
        };
        Ok(image)
    }
}

/// `kind` の新しいオブジェクトを、見せる参照 `refs` で作る。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: [`Kind::interface`] の区画を作り、参照 `refs` の `kind` のオブジェクトとして覚えて、その番地
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる。オブジェクトは覚えない
/// - 順序: 区画を作ってからオブジェクトを覚える
///
/// 篩型で絞らない: 参照の数はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, Kind) -> Result<u32, End>)]
pub(super) fn new_object(ctx: &mut Ctx<'_, '_, D3d9>, refs: u32, kind: Kind) -> Result<u32, End> {
    let addr = ctx.com_object(kind.interface())?;
    ctx.dll_mut().adopt(addr, refs, kind);
    Ok(addr)
}

/// 装置 `device` のものとして参照 1 のオブジェクトを作り、装置の参照を一つ取る。
///
/// # 契約
/// - 拒む: COM の区画を作れないか、装置の参照があふれれば `End`
/// - 後: 新しいオブジェクトの番地。装置の参照は一つ増える @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置の参照を増やした後で区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Kind) -> Result<u32, End>)]
pub(super) fn new_child(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, kind: Kind) -> Result<u32, End> {
    retain(ctx.dll_mut(), api, device)?;
    new_object(ctx, 1, kind)
}

/// `this` の参照を一つ増やし、増やした後の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 段の面ならテクスチャの、他はそのオブジェクトの参照が一つ増えた数。装置の持つ面が 0 から 1 になれば装置の参照も増える @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 変えうる d3d — 装置の参照を増やした後で面の参照があふれる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<u32, End>)]
pub(super) fn retain(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<u32, End> {
    let object = d3d.objects.get_mut(&this).ok_or(unsupported(api, D3d9Case::NotDirect3dObject))?;
    if let Kind::Surface(Surface::Level { texture, .. }) = &object.kind {
        let texture = *texture;
        return raise(d3d, api, texture);
    }
    if let (Kind::Surface(Surface::Implicit { device, .. }), 0) = (&object.kind, object.refs) {
        let device = *device;
        raise(d3d, api, device)?;
    }
    raise(d3d, api, this)
}

/// オブジェクト `this` の数だけを一つ増やす。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。あふれれば `Limit(Objects)`
/// - 後: 増やした後の数
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<u32, End>)]
fn raise(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<u32, End> {
    let object = d3d.objects.get_mut(&this).ok_or(unsupported(api, D3d9Case::NotDirect3dObject))?;
    object.raise().ok_or(End::Limit(Resource::Objects))
}

/// 参照を一つ減らした後のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lowered {
    /// 残る参照の数 (0 でない)。
    Left(u32),
    /// テクスチャの段の面。数えるのはテクスチャの参照。
    Shared {
        /// 面を持つテクスチャ。
        texture: u32,
    },
    /// 見せる参照が 0 に戻った、装置と共に作った面。装置の参照を返す。
    Hidden {
        /// 面を持つ装置。
        device: u32,
    },
    /// 参照が無くなった。
    Gone,
}

/// `this` の参照を一つ手放し、手放した後の数を返す。0 になればオブジェクトを消し、持っていた参照を手放す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`
/// - 後: 段の面ならテクスチャの、他はそのオブジェクトの参照が一つ減った数。0 になれば、装置の持つ面は残して装置の参照を返し、他は中身と区画を返して持ち主の参照を返す @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で領域か区画を返す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<u32, End>)]
pub(super) fn drop_reference(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<u32, End> {
    let object = ctx.dll_mut().objects.get_mut(&this).ok_or(unsupported(api, D3d9Case::NotDirect3dObject))?;
    match object.lower() {
        Lowered::Left(refs) => Ok(refs),
        Lowered::Shared { texture } => drop_reference(ctx, api, texture),
        Lowered::Hidden { device } => {
            drop_reference(ctx, api, device)?;
            Ok(0)
        }
        Lowered::Gone => {
            if let Some(owner) = destroy(ctx, this)? {
                drop_reference(ctx, api, owner)?;
            }
            Ok(0)
        }
    }
}

/// オブジェクト `this` を外し、中身の領域と区画を返す。参照を手放すべき持ち主を返す。
///
/// # 契約
/// - 前: `this` は参照の無くなったオブジェクト @caller
/// - 拒む: オブジェクトが無いか、領域か区画を返せなければ `End`
/// - 後: オブジェクトと、テクスチャの段の面・装置の面と、それらの中身が無い。装置なら IDirect3D9、他は装置
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で領域か区画を返す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32) -> Result<Option<u32>, End>)]
fn destroy(ctx: &mut Ctx<'_, '_, D3d9>, this: u32) -> Result<Option<u32>, End> {
    let object = ctx.dll_mut().objects.remove(&this).ok_or(state("消す Direct3D 9 のオブジェクトが無い"))?;
    let (owner, memory, children) = match object.kind {
        Kind::Factory | Kind::Validator(_) => (None, None, Vec::new()),
        Kind::Device(device) => (Some(device.factory), None, device.surfaces()),
        Kind::Surface(Surface::Level { texture, .. }) => (Some(texture), None, Vec::new()),
        Kind::Surface(Surface::Implicit { device, image } | Surface::Own { device, image }) => (Some(device), image.memory(), Vec::new()),
        Kind::Texture(texture) => (Some(texture.device), texture.memory, texture.surfaces()),
        Kind::VertexBuffer(buffer) => (Some(buffer.device), Some(buffer.base), Vec::new()),
        Kind::Declaration { device } | Kind::StateBlock { device } => (Some(device), None, Vec::new()),
    };
    if let Some(base) = memory {
        super::needs::release_resource(ctx, base)?;
    }
    for child in children {
        ctx.dll_mut().objects.remove(&child);
        ctx.free_com_object(child)?;
    }
    ctx.free_com_object(this)?;
    Ok(owner)
}

/// どのインターフェイスでも同じ AddRef — 増やした後の参照の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照を一つ増やした後の数 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置の参照を増やした後で面の参照があふれる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(retain(ctx.dll_mut(), "IUnknown::AddRef", this)?))
}

/// どのインターフェイスでも同じ Release — 手放した後の参照の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`
/// - 後: 参照を一つ減らした後の数。0 ならオブジェクトは無い (装置の持つ面は残る) @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(drop_reference(ctx, "IUnknown::Release", this)?))
}
