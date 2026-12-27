//! 装置の物の形。

use super::*;

/// SetPrivateData で持たせたもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(in crate::d3d9) enum Private {
    /// バイトの写し。
    Bytes(Vec<u8>),
    /// 参照を一つ持つ Direct3D 9 のオブジェクト (D3DSPD_IUNKNOWN)。
    Object(u32),
}

impl Private {
    /// 参照を一つ持つオブジェクト。
    pub(super) fn object(self) -> Option<u32> {
        match self {
            Private::Bytes(_) => None,
            Private::Object(object) => Some(object),
        }
    }
}

/// 一つのオブジェクト。
#[derive(Debug, Save)]
pub(in crate::d3d9) struct Object {
    /// 見せる参照の数。
    pub(super) refs: u32,
    /// 参照の数に現れない留めの数。
    pub(super) pins: u32,
    /// 持たせたデータ。
    pub(in crate::d3d9) private: BTreeMap<Guid, Private>,
    /// 優先の度合い (SetPriority)。
    pub(in crate::d3d9) priority: u32,
    /// 種類と状態。
    pub(super) kind: Kind,
}

/// 面の持ち主と中身。
#[derive(Debug, Save)]
pub(in crate::d3d9) enum Surface {
    /// テクスチャ `texture` の `level` 段 (中身はテクスチャが持つ)。
    Level {
        /// テクスチャのオブジェクト。
        texture: u32,
        /// 段の番号 (0 が最も大きい)。
        level: usize,
        /// 面の番号 (立方体でなければ 0)。
        face: usize,
    },
    /// 装置かスワップチェーンと共に作られた面 (裏の面と自動の深度の面)。
    Back {
        /// 裏の面なら、消えていないスワップチェーン。
        chain: Option<u32>,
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

/// 面の画素を写す・塗る方法 (StretchRect・ColorFill) の規則が見る、面の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::d3d9) enum Class {
    /// 描く先にできる DEFAULT の面。
    Target,
    /// CreateOffscreenPlainSurface の DEFAULT の面。
    Plain,
    /// 描く先にできない DEFAULT のテクスチャの段。
    Texture,
    /// 深度の面。
    Depth,
    /// SYSTEMMEM か MANAGED の面。
    Memory,
}

/// IDirect3DVertexBuffer9 か IDirect3DIndexBuffer9 の状態。
#[derive(Debug, Save)]
pub(in crate::d3d9) struct Buffer {
    /// 装置のオブジェクト。
    pub(in crate::d3d9) device: u32,
    /// バイト数。
    pub(in crate::d3d9) length: u32,
    /// 使い道 (D3DUSAGE_*)。
    pub(in crate::d3d9) usage: u32,
    /// 頂点の形 (D3DFVF) かインデックスの形式 (D3DFORMAT)。
    pub(in crate::d3d9) form: u32,
    /// 置き場所 (D3DPOOL)。
    pub(in crate::d3d9) pool: u32,
    /// 中身の先頭。
    pub(in crate::d3d9) base: Va,
}

/// オブジェクトの種類。
#[derive(Debug, Save)]
pub(in crate::d3d9) enum Kind {
    /// IDirect3D9。
    Factory,
    /// IDirect3DDevice9。
    Device(Box<Device>),
    /// IDirect3DSurface9。
    Surface(Surface),
    /// IDirect3DTexture9 か IDirect3DCubeTexture9。
    Texture(Texture),
    /// IDirect3DVertexBuffer9。
    VertexBuffer(Buffer),
    /// IDirect3DIndexBuffer9。
    IndexBuffer(Buffer),
    /// IDirect3DVertexDeclaration9。
    Declaration(Declaration),
    /// IDirect3DVertexShader9 か IDirect3DPixelShader9。
    Shader(Shader),
    /// IDirect3DShaderValidator9。
    Validator(Box<Validator>),
    /// IDirect3DStateBlock9。
    StateBlock(Block),
    /// IDirect3DSwapChain9。
    SwapChain(Chain),
    /// IDirect3DQuery9。
    Query(Query),
    /// IDirect3DVolume9 — 立体のテクスチャの段。
    Volume(VolumeLevel),
}

/// 立体のテクスチャの一つの段を指すオブジェクト。
#[derive(Clone, Copy, Debug, Save)]
pub(in crate::d3d9) struct VolumeLevel {
    /// テクスチャのオブジェクト。
    pub(in crate::d3d9) texture: u32,
    /// 段の番号。
    pub(in crate::d3d9) level: usize,
}
