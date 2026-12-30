//! ゲストの番地から状態を引く、オブジェクトの表。

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::faces::{Direct3dVersion, DrawVersion, SurfaceVersion};
use crate::held::{Device, Device7, VertexBuffer7};
use crate::planes::{Clipper, Palette};
use crate::scene::{ExecuteBuffer, Light, Material, Viewport};
use crate::surface::Surface;

/// 一つのオブジェクト。
#[derive(Debug, Save)]
pub struct Object {
    /// 参照の数。
    pub refs: u32,
    /// 種類と状態。
    pub kind: Kind,
    /// プロセスで作った順の番号 (同じ番地に後から作ったオブジェクトと見分ける。列挙の控え)。
    pub serial: u64,
}

/// オブジェクトの種類。
#[derive(Debug, Save)]
pub enum Kind {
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
    Viewport(Box<Viewport>),
    /// IDirect3DMaterial2・3。
    Material(Box<Material>),
    /// IDirect3DExecuteBuffer。
    ExecuteBuffer(Box<ExecuteBuffer>),
    /// IDirect3DLight。
    Light(Light),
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
    #[must_use]
    pub const fn core(&self) -> Option<u32> {
        match self {
            Self::DrawFace { core, version: _ } | Self::SurfaceFace { core, version: _ } | Self::Texture { core } | Self::Gamma { core } | Self::DeviceFace { core } | Self::MaterialFace { core } => Some(*core),
            Self::Device(_) | Self::Surface(_) | Self::Palette(_) | Self::Clipper(_) | Self::Direct3d { .. } | Self::Device7(_) | Self::VertexBuffer7(_) | Self::Viewport(_) | Self::Material(_) | Self::Light(_) | Self::ExecuteBuffer(_) => None,
        }
    }
}

/// プロセスの DirectDraw のオブジェクト: ゲストの番地から状態へ。
#[derive(Debug, Default, Save)]
pub struct Table {
    /// 番地ごとのオブジェクト。
    pub objects: BTreeMap<u32, Object>,
    /// 作ったオブジェクトの数 (次のオブジェクトの [`Object::serial`])。
    pub made: u64,
    /// SwapTextureHandles で入れ替えたテクスチャのハンドル。
    pub handles: crate::handles::Handles,
}

#[cfg(kani)]
mod proofs;
