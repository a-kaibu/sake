//! Direct3D 8 のオブジェクトの種類と、番地から引くことと、参照の数。
//!
//! 実機 (guest/d3d8init.golden・d3d8state.golden) の参照の数え方は一つの決まりになる:
//! - 参照が 0 から 1 になると持ち主 (装置は IDirect3D8、他は装置) の参照を一つ取り、1 から 0 になると返す。
//! - 裏の面・自動の深度の面・装置に据えた物・状態の塊の覚える物は、参照の数に現れない留め ([`pin`]) で残る。参照も留めも無くなると消える。
//! - テクスチャの段の面と立体の段の参照は、テクスチャの参照そのもの。
//! - 装置が消えると、装置を持ち主とする物が全て消える。

use sake::win::error::WinError;
use sake_save::Save;
use sake::win::args::ComObject;
use std::collections::BTreeMap;

use kome::Resource;

use super::screen::{self, Change, Finish};
use super::D3d8;
use super::buffer::Buffer;
use super::chain::Chain;
use super::device::Device;
use super::image::{Image, Place};
use super::texture::{Layout, Texture};
use super::vtables;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::Guid;
use sake::win::ole32::com::Interface;
use sake::win::state;

#[cfg(kani)]
mod proofs;

/// 一つのオブジェクト。
#[derive(Debug, Save)]
pub(super) struct Object {
    /// 見せる参照の数。
    #[save(1)]
    refs: u32,
    /// 参照の数に現れない留めの数。
    #[save(2)]
    pins: u32,
    /// 参照のある間、参照を一つ取っている物。
    #[save(3)]
    owner: Option<u32>,
    /// 私有のデータ。
    #[save(4)]
    pub(super) private: BTreeMap<Guid, Vec<u8>>,
    /// 優先の度合い。
    #[save(5)]
    pub(super) priority: u32,
    /// 種類と状態。
    #[save(6)]
    pub(super) kind: Kind,
}

/// テクスチャ `texture` の `index` 番目の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Level {
    /// テクスチャのオブジェクト。
    #[save(1)]
    pub(super) texture: u32,
    /// 段の番号 (立方体では面の番号に段の数を掛けて段を足したもの)。
    #[save(2)]
    pub(super) index: usize,
}

/// オブジェクトの種類。
#[derive(Debug, Save)]
pub(super) enum Kind {
    /// IDirect3D8。
    #[save(1)]
    Factory,
    /// IDirect3DDevice8。
    #[save(2)]
    Device(#[save(1)] Box<Device>),
    /// IDirect3DSwapChain8。
    #[save(3)]
    Chain(#[save(1)] Chain),
    /// 自分の中身を持つ IDirect3DSurface8。
    #[save(4)]
    Surface(#[save(1)] Image),
    /// テクスチャの段の IDirect3DSurface8。
    #[save(5)]
    Level(#[save(1)] Level),
    /// 立体のテクスチャの段の IDirect3DVolume8。
    #[save(6)]
    Volume(#[save(1)] Level),
    /// IDirect3DTexture8・IDirect3DCubeTexture8・IDirect3DVolumeTexture8。
    #[save(7)]
    Texture(#[save(1)] Texture),
    /// IDirect3DVertexBuffer8。
    #[save(8)]
    Vertices(#[save(1)] Buffer),
    /// IDirect3DIndexBuffer8。
    #[save(9)]
    Indices(#[save(1)] Buffer),
}

/// COM のインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Face {
    /// IDirect3D8。
    Factory,
    /// IDirect3DDevice8。
    Device,
    /// IDirect3DSwapChain8。
    Chain,
    /// IDirect3DSurface8。
    Surface,
    /// IDirect3DVolume8。
    Volume,
    /// IDirect3DTexture8・IDirect3DCubeTexture8・IDirect3DVolumeTexture8。
    Texture(Layout),
    /// IDirect3DVertexBuffer8。
    Vertices,
    /// IDirect3DIndexBuffer8。
    Indices,
}

impl Kind {
    /// この種類のオブジェクトのインターフェイス。
    ///
    /// # 契約
    /// - 後: 種類がただ一つに決めるインターフェイス @test(sake::guests d3d8init::the_default_host_matches_windows) @kani(d3d8_kind_interfaces)
    pub(super) const fn face(&self) -> Face {
        match self {
            Kind::Factory => Face::Factory,
            Kind::Device(_) => Face::Device,
            Kind::Chain(_) => Face::Chain,
            Kind::Surface(_) | Kind::Level(_) => Face::Surface,
            Kind::Volume(_) => Face::Volume,
            Kind::Texture(texture) => Face::Texture(texture.layout),
            Kind::Vertices(_) => Face::Vertices,
            Kind::Indices(_) => Face::Indices,
        }
    }
}

impl Face {
    /// 関数の表。作る所は表を選ばない。
    ///
    /// # 契約
    /// - 後: インターフェイスの表 @test(sake::guests d3d8init::the_default_host_matches_windows)
    const fn interface(self) -> &'static Interface {
        match self {
            Face::Factory => &vtables::IDIRECT3D8,
            Face::Device => &vtables::IDIRECT3DDEVICE8,
            Face::Chain => &vtables::IDIRECT3DSWAPCHAIN8,
            Face::Surface => &vtables::IDIRECT3DSURFACE8,
            Face::Volume => &vtables::IDIRECT3DVOLUME8,
            Face::Texture(Layout::Flat) => &vtables::IDIRECT3DTEXTURE8,
            Face::Texture(Layout::Cube) => &vtables::IDIRECT3DCUBETEXTURE8,
            Face::Texture(Layout::Volume) => &vtables::IDIRECT3DVOLUMETEXTURE8,
            Face::Vertices => &vtables::IDIRECT3DVERTEXBUFFER8,
            Face::Indices => &vtables::IDIRECT3DINDEXBUFFER8,
        }
    }
}

/// 参照を一つ減らした後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lowered {
    /// 残りの参照の数。
    refs: u32,
    /// 参照も留めも無くなり、消すか。
    gone: bool,
    /// 参照を返す持ち主。
    owner: Option<u32>,
}

impl Object {
    /// 参照を一つ増やす。
    ///
    /// # 契約
    /// - 拒む: 数があふれれば `None`
    /// - 後: 増やした後の数と、0 から 1 になったなら参照を一つ取る持ち主 @test(sake::guests d3d8init::the_default_host_matches_windows) @kani(d3d8_reference_counts)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (返すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<(u32, Option<u32>)>)]
    fn raise(&mut self) -> Option<(u32, Option<u32>)> {
        self.refs = self.refs.checked_add(1)?;
        Some((self.refs, if self.refs == 1 { self.owner } else { None }))
    }

    /// 参照を一つ減らす。
    ///
    /// # 契約
    /// - 拒む: 参照が無ければ `None`
    /// - 後: 減らした後の数、消すか、1 から 0 になったなら参照を返す持ち主 @test(sake::guests d3d8init::the_default_host_matches_windows) @kani(d3d8_reference_counts)
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self) -> Option<Lowered>)]
    fn lower(&mut self) -> Option<Lowered> {
        self.refs = self.refs.checked_sub(1)?;
        let last = self.refs == 0;
        Some(Lowered { refs: self.refs, gone: last && self.pins == 0, owner: if last { self.owner } else { None } })
    }

    /// アプリが参照を持っているか。
    ///
    /// # 契約
    /// - 後: 見せる参照が 0 でなければ真 @test(sake::guests d3d8init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) const fn is_held(&self) -> bool {
        self.refs > 0
    }
}

impl D3d8 {
    /// 番地 `this` のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: オブジェクトでなければ `api` の `End`
    /// - 後: オブジェクトの状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) fn object(&self, api: &'static str, this: u32) -> Result<&Object, End> {
        self.objects.get(&this).ok_or(unsupported(api, D3d8Case::NotDirect3dObject))
    }

    /// 番地 `this` のオブジェクトを変えるもの。
    ///
    /// # 契約
    /// - 拒む: オブジェクトでなければ `api` の `End`
    /// - 後: オブジェクトの状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Object, End>)]
    pub(super) fn object_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Object, End> {
        self.objects.get_mut(&this).ok_or(unsupported(api, D3d8Case::NotDirect3dObject))
    }

    /// `this` が IDirect3D8 であることを確かめる。
    ///
    /// # 契約
    /// - 拒む: IDirect3D8 でなければ `api` の `End`
    /// - 後: `this` は IDirect3D8 @test(sake::guests d3d8caps::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) fn factory(&self, api: &'static str, this: u32) -> Result<(), End> {
        if matches!(self.object(api, this)?.kind, Kind::Factory) { Ok(()) } else { Err(unsupported(api, D3d8Case::NotDirect3dObject)) }
    }

    /// IDirect3DDevice8 `this`。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でなければ `api` の `End`
    /// - 後: 装置の状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) fn device(&self, api: &'static str, this: u32) -> Result<&Device, End> {
        let Kind::Device(device) = &self.object(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(device)
    }

    /// IDirect3DDevice8 `this` を変えるもの。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でなければ `api` の `End`
    /// - 後: 装置の状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Device, End>)]
    pub(super) fn device_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Device, End> {
        let Kind::Device(device) = &mut self.object_mut(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(device)
    }

    /// IDirect3DSwapChain8 `this`。
    ///
    /// # 契約
    /// - 拒む: IDirect3DSwapChain8 でなければ `api` の `End`
    /// - 後: スワップチェーンの状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) fn chain(&self, api: &'static str, this: u32) -> Result<&Chain, End> {
        let Kind::Chain(chain) = &self.object(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(chain)
    }

    /// テクスチャ `this`。
    ///
    /// # 契約
    /// - 拒む: テクスチャでなければ `api` の `End`
    /// - 後: テクスチャの状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) fn texture(&self, api: &'static str, this: u32) -> Result<&Texture, End> {
        let Kind::Texture(texture) = &self.object(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(texture)
    }

    /// テクスチャ `this` を変えるもの。
    ///
    /// # 契約
    /// - 拒む: テクスチャでなければ `api` の `End`
    /// - 後: テクスチャの状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Texture, End>)]
    pub(super) fn texture_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Texture, End> {
        let Kind::Texture(texture) = &mut self.object_mut(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(texture)
    }

    /// 頂点か番号のバッファ `this`。
    ///
    /// # 契約
    /// - 拒む: バッファでなければ `api` の `End`
    /// - 後: バッファの状態 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) fn buffer(&self, api: &'static str, this: u32) -> Result<&Buffer, End> {
        let (Kind::Vertices(buffer) | Kind::Indices(buffer)) = &self.object(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(buffer)
    }

    /// 段の面か立体の段 `this` の、テクスチャと段の番号。
    ///
    /// # 契約
    /// - 拒む: テクスチャの段でなければ `None`
    /// - 後: テクスチャと番号 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) fn level(&self, this: u32) -> Option<Level> {
        match self.objects.get(&this)?.kind {
            Kind::Level(level) | Kind::Volume(level) => Some(level),
            Kind::Factory | Kind::Device(_) | Kind::Chain(_) | Kind::Surface(_) | Kind::Texture(_) | Kind::Vertices(_) | Kind::Indices(_) => None,
        }
    }

    /// 面か立体の段 `this` の中身。
    ///
    /// # 契約
    /// - 拒む: 面か立体の段でなければ `api` の `End`
    /// - 後: 段の面ならテクスチャの段の中身、他は面の中身 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) fn image(&self, api: &'static str, this: u32) -> Result<&Image, End> {
        if let Some(level) = self.level(this) {
            return self.texture(api, level.texture)?.images.get(level.index).ok_or(state("面の指すテクスチャの段が無い"));
        }
        let Kind::Surface(image) = &self.object(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(image)
    }

    /// 面か立体の段 `this` の中身を変えるもの。
    ///
    /// # 契約
    /// - 拒む: 面か立体の段でなければ `api` の `End`
    /// - 後: 段の面ならテクスチャの段の中身、他は面の中身 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Image, End>)]
    pub(super) fn image_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Image, End> {
        if let Some(level) = self.level(this) {
            return self.texture_mut(api, level.texture)?.images.get_mut(level.index).ok_or(state("面の指すテクスチャの段が無い"));
        }
        let Kind::Surface(image) = &mut self.object_mut(api, this)?.kind else {
            return Err(unsupported(api, D3d8Case::NotDirect3dObject));
        };
        Ok(image)
    }

    /// 参照と留めを数える物。
    ///
    /// # 契約
    /// - 後: テクスチャの段ならテクスチャ、他は `this` @test(sake::guests d3d8init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    fn counted(&self, this: u32) -> u32 {
        self.level(this).map_or(this, |level| level.texture)
    }

    /// 資源の持ち主の装置。
    ///
    /// # 契約
    /// - 拒む: 持ち主の無い物なら `api` の `End`
    /// - 後: 装置のオブジェクト @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) fn owner(&self, api: &'static str, this: u32) -> Result<u32, End> {
        self.object(api, self.counted(this))?.owner.ok_or(unsupported(api, D3d8Case::NotDirect3dObject))
    }

    /// 装置 `device` を持ち主とする、参照のある物が条件 `lost` を満たすか。
    ///
    /// # 契約
    /// - 後: 一つでも満たせば真 @test(sake::guests d3d8init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub(super) fn any_held(&self, device: u32, lost: fn(&Kind) -> bool) -> bool {
        self.objects.values().any(|object| object.owner == Some(device) && object.is_held() && lost(&object.kind))
    }
}

/// 種類 `kind` の新しいオブジェクトを作る。
///
/// # 契約
/// - 拒む: 尽きた資源なら `End`
/// - 後: 参照が `refs` で留めの無いオブジェクトの番地。参照があれば持ち主の参照を一つ取った @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で持ち主の参照を取れずに止まる
///
/// 篩型で絞らない: 語はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, u32, Option<u32>, Kind) -> Result<u32, End>)]
pub(super) fn new_object(ctx: &mut Ctx<'_, '_, D3d8>, refs: u32, owner: Option<u32>, kind: Kind) -> Result<u32, End> {
    let addr = ctx.com_object(kind.face().interface())?;
    ctx.dll_mut().objects.insert(addr, Object { refs, pins: 0, owner, private: BTreeMap::new(), priority: 0, kind });
    if let (Some(owner), 1..) = (owner, refs) {
        retain(ctx.dll_mut(), "Direct3DCreate8", owner)?;
    }
    Ok(addr)
}

/// オブジェクト `this` の参照を一つ増やす。
///
/// # 契約
/// - 拒む: オブジェクトでないか、数があふれれば `End`
/// - 後: 増やした後の数。0 から 1 になれば持ち主の参照も一つ増えた @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 変えうる d3d — 自分の数を増やした後で持ち主の数があふれて止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d8, &str, u32) -> Result<u32, End>)]
pub(super) fn retain(d3d: &mut D3d8, api: &'static str, this: u32) -> Result<u32, End> {
    let this = d3d.counted(this);
    let (refs, owner) = d3d.object_mut(api, this)?.raise().ok_or(End::Limit(Resource::Objects))?;
    if let Some(owner) = owner {
        retain(d3d, api, owner)?;
    }
    Ok(refs)
}

/// オブジェクト `this` の参照を一つ減らす。
///
/// # 契約
/// - 拒む: オブジェクトでないか、参照が無いか、メモリを返せなければ `End`
/// - 後: 減らした後の数。0 になれば持ち主の参照も一つ減り、留めも無ければ消えた @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<u32, End>)]
pub(super) fn drop_reference(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32) -> Result<u32, End> {
    let this = ctx.dll().counted(this);
    let lowered = ctx.dll_mut().object_mut(api, this)?.lower().ok_or(unsupported(api, D3d8Case::NotDirect3dObject))?;
    if lowered.gone {
        destroy(ctx, api, this)?;
    }
    if let Some(owner) = lowered.owner {
        drop_reference(ctx, api, owner)?;
    }
    Ok(lowered.refs)
}

/// オブジェクト `this` を参照の数に現れずに留める。
///
/// # 契約
/// - 拒む: オブジェクトでないか、数があふれれば `End`
/// - 後: 留めが一つ増えた @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d8, &str, u32) -> Result<(), End>)]
pub(super) fn pin(d3d: &mut D3d8, api: &'static str, this: u32) -> Result<(), End> {
    let this = d3d.counted(this);
    let object = d3d.object_mut(api, this)?;
    object.pins = object.pins.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    Ok(())
}

/// オブジェクト `this` の留めを一つ外す。
///
/// # 契約
/// - 拒む: 留めが無いか、メモリを返せなければ `End`
/// - 後: 留めが一つ減り、参照も留めも無くなれば消えた @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<(), End>)]
pub(super) fn unpin(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32) -> Result<(), End> {
    let this = ctx.dll().counted(this);
    let object = ctx.dll_mut().object_mut(api, this)?;
    object.pins = object.pins.checked_sub(1).ok_or(state("留めていない Direct3D 8 のオブジェクト"))?;
    if (object.refs, object.pins) == (0, 0) { destroy(ctx, api, this) } else { Ok(()) }
}

/// オブジェクト `this` と、その持つメモリと子を消す。
///
/// # 契約
/// - 拒む: 無いオブジェクトか、メモリを返せなければ `End`
/// - 後: `this` と、装置なら装置を持ち主とする物、テクスチャなら渡した段が消えた。スワップチェーンは裏の面の留めを外した @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<(), End>)]
fn destroy(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32) -> Result<(), End> {
    let object = ctx.dll_mut().objects.remove(&this).ok_or(state("消す Direct3D 8 のオブジェクトが無い"))?;
    let memory = match object.kind {
        Kind::Factory | Kind::Level(_) | Kind::Volume(_) => None,
        Kind::Device(_) => {
            let mut family = Vec::new();
            for (addr, child) in &ctx.dll().objects {
                if child.owner == Some(this) {
                    family.push(*addr);
                }
            }
            for child in family {
                destroy(ctx, api, child)?;
            }
            None
        }
        Kind::Chain(chain) => {
            for back in chain.backs {
                unpin(ctx, api, back)?;
            }
            None
        }
        Kind::Surface(image) => match image.place {
            Place::Guest(base) => Some(base),
            Place::Host(_) | Place::Depth(_) => None,
        },
        Kind::Texture(texture) => {
            for level in texture.handed.into_values() {
                destroy(ctx, api, level)?;
            }
            texture.memory
        }
        Kind::Vertices(buffer) | Kind::Indices(buffer) => Some(buffer.base),
    };
    if let Some(base) = memory {
        ctx.free_surface_memory(base)?;
    }
    ctx.free_com_object(this)
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: [`retain`] の拒むもの
/// - 後: 増やした後の参照の数 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを引けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(retain(ctx.dll_mut(), "IUnknown::AddRef", this.0)?))
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: [`drop_reference`] の拒むもの
/// - 後: 減らした後の参照の数。0 になれば持ち主の参照も返した @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 0 になった物を消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    let refs = drop_reference(ctx, "IUnknown::Release", this.0)?;
    let gone = ctx.dll().full.keys().copied().find(|device| !ctx.dll().objects.contains_key(device));
    match gone.and_then(|device| ctx.dll_mut().full.remove(&device)) {
        Some(full) => {
            if full.presented {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            screen::run(ctx, Change::new(Some(full), Some(screen::home(full)), None, Finish::Released { refs }))
        }
        None => Ok(Reply::Return(refs)),
    }
}
