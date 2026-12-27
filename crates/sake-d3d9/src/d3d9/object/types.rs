//! 装置の物の形。

use super::*;

/// SetPrivateData で持たせたもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(in crate::d3d9) enum Private {
    /// バイトの写し。
    #[save(1)]
    Bytes(#[save(1)] Vec<u8>),
    /// 参照を一つ持つ Direct3D 9 のオブジェクト (D3DSPD_IUNKNOWN)。
    #[save(2)]
    Object(#[save(1)] u32),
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
    #[save(1)]
    pub(super) refs: u32,
    /// 参照の数に現れない留めの数。
    #[save(2)]
    pub(super) pins: u32,
    /// 持たせたデータ。
    #[save(3)]
    pub(in crate::d3d9) private: BTreeMap<Guid, Private>,
    /// 優先の度合い (SetPriority)。
    #[save(4)]
    pub(in crate::d3d9) priority: u32,
    /// 種類と状態。
    #[save(5)]
    pub(super) kind: Kind,
}

/// 面の持ち主と中身。
#[derive(Debug, Save)]
pub(in crate::d3d9) enum Surface {
    /// テクスチャ `texture` の `level` 段 (中身はテクスチャが持つ)。
    #[save(1)]
    Level {
        /// テクスチャのオブジェクト。
        #[save(1)]
        texture: u32,
        /// 段の番号 (0 が最も大きい)。
        #[save(2)]
        level: usize,
        /// 面の番号 (立方体でなければ 0)。
        #[save(3, absent = 0)]
        face: usize,
    },
    /// 装置かスワップチェーンと共に作られた面 (裏の面と自動の深度の面)。
    #[save(2)]
    Back {
        /// 裏の面なら、消えていないスワップチェーン。
        #[save(1)]
        chain: Option<u32>,
        /// 装置のオブジェクト。
        #[save(2)]
        device: u32,
        /// 中身。
        #[save(3)]
        image: Image,
    },
    /// ゲストが作った面。
    #[save(3)]
    Own {
        /// 装置のオブジェクト。
        #[save(1)]
        device: u32,
        /// 中身。
        #[save(2)]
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
    #[save(1)]
    pub(in crate::d3d9) device: u32,
    /// バイト数。
    #[save(2)]
    pub(in crate::d3d9) length: u32,
    /// 使い道 (D3DUSAGE_*)。
    #[save(3)]
    pub(in crate::d3d9) usage: u32,
    /// 頂点の形 (D3DFVF) かインデックスの形式 (D3DFORMAT)。
    #[save(4)]
    pub(in crate::d3d9) form: u32,
    /// 置き場所 (D3DPOOL)。
    #[save(5)]
    pub(in crate::d3d9) pool: u32,
    /// 中身の先頭。
    #[save(6)]
    pub(in crate::d3d9) base: Va,
}

/// オブジェクトの種類。
#[derive(Debug, Save)]
pub(in crate::d3d9) enum Kind {
    /// IDirect3D9。
    #[save(1)]
    Factory,
    /// IDirect3DDevice9。
    #[save(2)]
    Device(#[save(1)] Box<Device>),
    /// IDirect3DSurface9。
    #[save(3)]
    Surface(#[save(1)] Surface),
    /// IDirect3DTexture9 か IDirect3DCubeTexture9。
    #[save(4)]
    Texture(#[save(1)] Texture),
    /// IDirect3DVertexBuffer9。
    #[save(5)]
    VertexBuffer(#[save(1)] Buffer),
    /// IDirect3DIndexBuffer9。
    #[save(6)]
    IndexBuffer(#[save(1)] Buffer),
    /// IDirect3DVertexDeclaration9。
    #[save(7)]
    Declaration(#[save(1)] Declaration),
    /// IDirect3DVertexShader9 か IDirect3DPixelShader9。
    #[save(8)]
    Shader(#[save(1)] Shader),
    /// IDirect3DShaderValidator9。
    #[save(9)]
    Validator(#[save(1)] Box<Validator>),
    /// IDirect3DStateBlock9。
    #[save(10)]
    StateBlock(#[save(1)] Block),
    /// IDirect3DSwapChain9。
    #[save(11)]
    SwapChain(#[save(1)] Chain),
    /// IDirect3DQuery9。
    #[save(12)]
    Query(#[save(1)] Query),
    /// IDirect3DVolume9 — 立体のテクスチャの段。
    #[save(13)]
    Volume(#[save(1)] VolumeLevel),
}

/// 立体のテクスチャの一つの段を指すオブジェクト。
#[derive(Clone, Copy, Debug, Save)]
pub(in crate::d3d9) struct VolumeLevel {
    /// テクスチャのオブジェクト。
    #[save(1)]
    pub(in crate::d3d9) texture: u32,
    /// 段の番号。
    #[save(2)]
    pub(in crate::d3d9) level: usize,
}
