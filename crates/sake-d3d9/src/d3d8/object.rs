//! Direct3D 8 のオブジェクトの種類と、番地から引くことと、参照の数。
//!
//! 実機 (guest/d3d8init.golden・d3d8state.golden) の参照の数え方は一つの決まりになる:
//! - 参照が 0 から 1 になると持ち主 (装置は IDirect3D8、他は装置) の参照を一つ取り、1 から 0 になると返す。
//! - 裏の面・自動の深度の面・装置に据えた物・状態の塊の覚える物は、参照の数に現れない留め ([`pin`]) で残る。参照も留めも無くなると消える。
//! - テクスチャの段の面と立体の段の参照は、テクスチャの参照そのもの。
//! - 装置が消えると、装置を持ち主とする物が全て消える。

mod lookup;

use sake::win::error::WinError;
use sake_save::Save;
use sake::win::args::ComObject;
use sake_ordered::BTreeMap;

use super::screen::{self, Change, Finish};
use super::D3d8;
use super::buffer::Buffer;
use super::chain::Chain;
use super::device::Device;
use super::image::Image;
use super::texture::{Layout, Texture};
use super::vtables;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::Guid;
use sake_d3d9_core::common::lives::keeper;
pub(super) use self::counts::{drop_reference, pin, retain, unpin};
use sake::win::ole32::com::Interface;
use sake::win::state;

mod counts;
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

impl Object {
    /// アプリが参照を持っているか。
    ///
    /// # 契約
    /// - 後: 見せる参照が 0 でなければ真 @test(sake::guests d3d8init::the_default_host_matches_windows)
    pub(super) const fn is_held(&self) -> bool {
        self.refs > 0
    }
}

/// 種類 `kind` の新しいオブジェクトを作る。
///
/// # 契約
/// - 拒む: 尽きた資源なら `End`
/// - 後: 参照が `refs` で留めの無いオブジェクトの番地。参照があれば持ち主の参照を一つ取った @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 区画を作った後で持ち主の参照を取れずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, u32, Option<u32>, Kind) -> Result<u32, End>)]
pub(super) fn new_object(ctx: &mut Ctx<'_, '_, D3d8>, refs: u32, owner: Option<u32>, kind: Kind) -> Result<u32, End> {
    let addr = ctx.com_object(kind.face().interface())?;
    ctx.dll_mut().objects.insert(addr, Object { refs, pins: 0, owner, private: BTreeMap::new(), priority: 0, kind });
    if let (Some(owner), 1..) = (owner, refs) {
        retain(ctx.dll_mut(), "Direct3DCreate8", owner)?;
    }
    Ok(addr)
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: [`retain`] の拒むもの
/// - 後: 増やした後の参照の数 @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — オブジェクトを引けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(retain(ctx.dll_mut(), "IUnknown::AddRef", this.0)?))
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: [`drop_reference`] の拒むもの
/// - 後: 減らした後の参照の数。0 になれば持ち主の参照も返した @test(sake::guests d3d8init::the_default_host_matches_windows)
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
