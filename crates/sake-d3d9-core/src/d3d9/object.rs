//! Direct3D 9 のオブジェクトの種類と状態、参照の数え方に要ること。

use sake_save::Save;
use sake_winapi::guest::Va;

use super::block::Block;
use super::chain::Chain;
use super::declaration::Declaration;
use super::device::Device;
use super::image::{Image, POOL_DEFAULT};
use super::query::Query;
use super::reset::Held;
use super::shader::Shader;
use super::texture::{Form, Texture};
use super::validator::Validator;
use crate::common::table;
use sake_shader::validate::Stage;

pub use faces::ComKind;

/// SetPrivateData で持たせたもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Private {
    /// バイトの写し。
    Bytes(Vec<u8>),
    /// 参照を一つ持つ Direct3D 9 のオブジェクト (D3DSPD_IUNKNOWN)。
    Object(u32),
}

impl table::Held for Private {
    fn referenced(&self) -> Option<u32> {
        match self {
            Private::Bytes(_) => None,
            Private::Object(object) => Some(*object),
        }
    }
}

/// 一つのオブジェクト。
pub type Object = table::Object<Kind, Private>;

/// 面の持ち主と中身。
#[derive(Debug, Save)]
pub enum Surface {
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
pub enum Class {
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
pub struct Buffer {
    /// 装置のオブジェクト。
    pub device: u32,
    /// バイト数。
    pub length: u32,
    /// 使い道 (D3DUSAGE_*)。
    pub usage: u32,
    /// 頂点の形 (D3DFVF) かインデックスの形式 (D3DFORMAT)。
    pub form: u32,
    /// 置き場所 (D3DPOOL)。
    pub pool: u32,
    /// 中身の先頭。
    pub base: Va,
}

/// オブジェクトの種類。
#[derive(Debug, Save)]
pub enum Kind {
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
pub struct VolumeLevel {
    /// テクスチャのオブジェクト。
    pub texture: u32,
    /// 段の番号。
    pub level: usize,
}

impl Kind {
    /// この種類のオブジェクトのインターフェイス。
    ///
    /// # 契約
    /// - 後: 種類がただ一つに決めるインターフェイス @kani(d3d9_kind_interfaces) @test(sake::guests d3d9init::the_default_host_matches_windows)
    #[must_use]
    pub const fn com_kind(&self) -> ComKind {
        match self {
            Kind::Factory => ComKind::Factory,
            Kind::Device(_) => ComKind::Device,
            Kind::Surface(_) => ComKind::Surface,
            Kind::Texture(Texture { form: Form::Flat, .. }) => ComKind::Texture,
            Kind::Texture(Texture { form: Form::Cube, .. }) => ComKind::CubeTexture,
            Kind::VertexBuffer(_) => ComKind::VertexBuffer,
            Kind::IndexBuffer(_) => ComKind::IndexBuffer,
            Kind::Declaration(_) => ComKind::Declaration,
            Kind::Shader(shader) => match shader.stage() {
                Stage::Vertex => ComKind::VertexShader,
                Stage::Pixel => ComKind::PixelShader,
            },
            Kind::Validator(_) => ComKind::Validator,
            Kind::StateBlock(_) => ComKind::StateBlock,
            Kind::SwapChain(_) => ComKind::SwapChain,
            Kind::Query(_) => ComKind::Query,
            Kind::Texture(Texture { form: Form::Volume, .. }) => ComKind::VolumeTexture,
            Kind::Volume(_) => ComKind::Volume,
        }
    }

    /// 見せる参照が 0 でない間、参照を一つ持つ相手。
    ///
    /// # 契約
    /// - 後: 装置の作った物は装置、装置は IDirect3D9、段の面と立体の段と IDirect3D9 と検査器は無し @test(tests::kinds_report_their_owner)
    #[must_use]
    pub const fn owner(&self) -> Option<u32> {
        match self {
            Kind::Factory | Kind::Validator(_) | Kind::Surface(Surface::Level { .. }) | Kind::Volume(_) => None,
            Kind::Device(device) => Some(device.factory),
            Kind::Texture(texture) => Some(texture.device),
            Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => Some(buffer.device),
            Kind::Surface(Surface::Back { device, .. } | Surface::Own { device, .. }) => Some(*device),
            Kind::Declaration(declaration) => Some(declaration.device()),
            Kind::StateBlock(block) => Some(block.device),
            Kind::SwapChain(chain) => Some(chain.device),
            Kind::Query(query) => Some(query.device()),
            Kind::Shader(shader) => Some(shader.device()),
        }
    }

    /// 装置の作った物としての、Reset から見た種類。装置の作った物でなければ `None`。
    ///
    /// # 契約
    /// - 後: Reset が見る種類。装置の作った物でなければ `None` @test(tests::kinds_report_their_owner)
    #[must_use]
    pub fn held(&self, implicit: bool) -> Option<Held> {
        let resource = |pool: u32| Held::Resource { default_pool: pool == POOL_DEFAULT };
        match self {
            Kind::Factory | Kind::Validator(_) | Kind::Device(_) | Kind::Volume(_) | Kind::Surface(Surface::Level { .. }) => None,
            Kind::Surface(Surface::Back { .. }) => Some(Held::DeviceSurface),
            Kind::Surface(Surface::Own { image, .. }) => Some(resource(image.shape.pool)),
            Kind::Texture(texture) => Some(Held::Resource { default_pool: texture.images().iter().any(|image| image.shape.pool == POOL_DEFAULT) }),
            Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => Some(resource(buffer.pool)),
            Kind::SwapChain(_) => Some(if implicit { Held::ImplicitChain } else { Held::AdditionalChain }),
            Kind::StateBlock(_) => Some(Held::StateBlock),
            Kind::Query(_) => Some(Held::Query),
            Kind::Shader(_) => Some(Held::Shader),
            Kind::Declaration(_) => Some(Held::Declaration),
        }
    }
}

mod faces;
mod lives;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
