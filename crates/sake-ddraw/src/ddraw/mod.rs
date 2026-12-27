//! DirectDraw 7: ddraw.dll の `DirectDrawCreateEx` と、IDirectDraw7・IDirectDraw・
//! IDirectDrawSurface7・IDirectDrawPalette・IDirectDrawClipper の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`sake::win::ole32::com`]) で、その番地から状態を引く。面の画素は
//! ゲストのメモリに置き、Lock はその番地を返す。主面への転送は、クリッパのウィンドウの面へ書いて
//! ホストへ見せる。返す値は Windows 実機の出力 (guest/ddraw.golden) で確かめる。

mod held;
mod planes;
pub(crate) use held::{Early, Device7, VertexBuffer7, VertexBufferVersion, Device, Backing};
pub(crate) use planes::{Chain, Held, Surface, Entries, Palette, ClipList, Clipper};

pub mod cases;
mod classes;
pub mod api;
mod ask;
mod attach;
mod between;
mod clippers; pub mod cover; mod flip; mod gamma; mod lock; mod palettes; mod screen;
mod create;
pub(crate) mod drivers;
mod formats;
mod make;
pub(crate) mod faces;
mod lineup;
pub(crate) mod modes;
mod needs;
pub mod d3d;
mod desc;
pub(crate) mod query;
#[cfg(kani)]
mod proofs;
mod refs;
pub(crate) mod search;
mod tables;
mod surface;
mod tex;
mod transfer;
pub mod vtables;

use sake_ddraw_core::palette;
use sake_user32::desk::Desk;
use sake_ddraw_core::devices::{DeviceFace, Edition};
pub(crate) use sake_ddraw_core::devices::Rasterizer;
use sake_save::Save;
use sake_ordered::BTreeMap;

use self::attach::{Links, Role};
use sake_raster::surface::plane::{Format, Plane, Rect};
use self::create::Plan;
use self::desc::{Caps2, PixelFormat};
use self::faces::{Direct3dVersion, DrawVersion, Faces, Known, Maker, SurfaceVersion, TextureVersion};

use sake::win::args::Hwnd;

/// 一つのオブジェクト。
#[derive(Debug, Save)]
pub(crate) struct Object {
    /// 参照の数。
    pub(crate) refs: u32,
    /// 種類と状態。
    pub(crate) kind: Kind,
    /// プロセスで作った順の番号 (同じ番地に後から作ったオブジェクトと見分ける。[`search::Listed`])。
    pub(crate) serial: u64,
}

/// オブジェクトの種類。
#[derive(Debug, Save)]
pub(crate) enum Kind {
    /// DirectDraw の本体。番地は作った版のインターフェイスである。
    Device(Box<Device>),
    /// DirectDraw の、作った版でないインターフェイス。
    DrawFace {
        /// 本体。
        core: u32,
        /// 版。
        version: DrawVersion,
    },
    /// 面の本体。番地は作った版のインターフェイスである。
    Surface(Box<Surface>),
    /// 面の、作った版でないインターフェイス。
    SurfaceFace {
        /// 本体。
        core: u32,
        /// 版。
        version: SurfaceVersion,
    },
    /// IDirectDrawPalette。
    Palette(Palette),
    /// IDirectDrawClipper。
    Clipper(Clipper),
    /// IDirect3D の版ごとのインターフェイス。参照は自ら数えず、`owner` の参照として数える (guest/ddshare.golden)。DirectDraw の本体がある間は消えない。
    Direct3d {
        /// 初めに問い合わせた DirectDraw のインターフェイス。
        owner: u32,
        /// 版。
        version: Direct3dVersion,
    },
    /// IDirect3DTexture と IDirect3DTexture2。参照は自ら数えず、面を作った版のインターフェイスの参照として数える (guest/ddfaces.golden)。
    Texture {
        /// 面の本体。
        core: u32,
    },
    /// IDirectDrawGammaControl。面のもう一つのインターフェイスで、参照を自ら数える (guest/ddgamma.golden)。
    Gamma {
        /// 面の本体。
        core: u32,
    },
    /// IDirect3DDevice7。Direct3D の描画の装置。
    Device7(Box<Device7>),
    /// IDirect3DVertexBuffer7。Direct3D の頂点バッファ。
    VertexBuffer7(VertexBuffer7),
    /// Direct3D 6 までの装置の、作ったときに渡したものの他のインターフェイス。参照は本体が数える。
    DeviceFace {
        /// 装置の本体。
        core: u32,
    },
    /// IDirect3DViewport・2・3。
    Viewport(Box<d3d::view::Viewport>),
    /// IDirect3DMaterial2・3。
    Material(Box<d3d::matter::Material>),
    /// IDirect3DExecuteBuffer。
    ExecuteBuffer(Box<d3d::execute::ExecuteBuffer>),
    /// IDirect3DLight。
    Light(d3d::matter::Light),
    /// 材料の、作った版でないインターフェイス。参照は本体が数える。
    MaterialFace {
        /// 材料の本体。
        core: u32,
    },
}

impl Kind {
    /// 版ごとのインターフェイスの指す本体。
    ///
    /// # 契約
    /// - 拒む: 本体そのものと、版を持たないオブジェクトは `None`
    /// - 後: インターフェイスの覚えた本体の番地 @kani(ddraw_faces_lead_to_their_core) @test(sake::guests ddfaces::the_default_host_matches_windows)
    pub(crate) const fn core(&self) -> Option<u32> {
        match self {
            Self::DrawFace { core, version: _ } | Self::SurfaceFace { core, version: _ } | Self::Texture { core } | Self::Gamma { core } | Self::DeviceFace { core } | Self::MaterialFace { core } => Some(*core),
            Self::Device(_) | Self::Surface(_) | Self::Palette(_) | Self::Clipper(_) | Self::Direct3d { .. } | Self::Device7(_) | Self::VertexBuffer7(_) | Self::Viewport(_) | Self::Material(_) | Self::Light(_) | Self::ExecuteBuffer(_) => None,
        }
    }
}

/// 作った DirectDraw への参照。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Owner {
    /// 作った DirectDraw のインターフェイス。
    pub(crate) face: u32,
    /// `face` に持つ参照の数。
    pub(crate) refs: u32,
}

impl Owner {
    /// 作った DirectDraw の参照を持たない面の持ち主 (DuplicateSurface の写し、ミップマップの段とキューブの面、試しに作る面)。
    ///
    /// # 契約
    /// - 後: `face` に持つ参照は 0 で、面が消えても本体の参照の数は変わらない @kani(ddraw_copies_hold_nothing) @test(sake::guests ddhold::any_working_host_matches_windows)
    pub(super) const fn borrowed(face: u32) -> Self {
        Self { face, refs: 0 }
    }
}

/// 状態ブロックの中身 — (種類, (ステート, 値) の列)。種類 0 は begin/end の録画。
#[derive(Debug, Save)]
pub(crate) struct StateBlock(pub(crate) u32, pub(crate) Vec<(u32, u32)>);

/// プロセスの DirectDraw のオブジェクト: ゲストの番地から状態へ。
#[derive(Debug, Default, Save)]
pub struct Ddraw {
    pub(crate) objects: BTreeMap<u32, Object>,
    /// 作ったオブジェクトの数 (次のオブジェクトの [`Object::serial`])。
    pub(crate) made: u64,
    /// SwapTextureHandles で入れ替えたテクスチャのハンドル。
    pub(crate) handles: sake_ddraw_core::handles::Handles,
}

pub(crate) use sake_ddraw_core::creation::{DDSCAPS_ZBUFFER, DDSCAPS_PRIMARYSURFACE, DDSCAPS_TEXTURE, DDSCAPS_3DDEVICE, DDSCAPS_VIDEOMEMORY, DDSCAPS_LOCALVIDMEM};

sake::win::leaf::leaf!(Ddraw, Ddraw, continues cover::Next, over Desk, interfaces &vtables::INTERFACES, classes &classes::CLASSES);

/// この DLL の関数の表。win/ddraw/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
    &drivers::APIS,
];

impl sake::win::ctx::SetsLastError for Ddraw {}
