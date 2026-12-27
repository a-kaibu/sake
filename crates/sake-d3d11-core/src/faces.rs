//! ゲストに見せる面と、QueryInterface の答え。

use super::states::Class;
use sake_save::Save;
mod iid;
mod shape;
pub use iid::*;
pub use shape::Shape;

impl Face {
    /// 種類 `class` の状態の D3D10 の面。
    ///
    /// # 契約
    /// - 後: 混ぜ方は ID3D10BlendState と ID3D10BlendState1 の一つの面 @test(tests::states_answer_direct3d_10_with_one_face_per_kind)
    #[must_use]
    pub const fn legacy_state(class: Class) -> Self {
        match class {
            Class::Blend => Self::D3d10Blend,
            Class::Depth => Self::D3d10Depth,
            Class::Raster => Self::D3d10Raster,
            Class::Sampler => Self::D3d10Sampler,
        }
    }
}

/// ゲストに見せる面 (仮想関数の表) の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Face {
    /// そのオブジェクトの主な面。
    #[save(1)]
    Main,
    /// 主な面と違う番地の IUnknown。
    #[save(2)]
    Unknown,
    /// 装置の IDXGIDevice3。
    #[save(3)]
    DxgiDevice,
    /// 資源と見え方の IDXGIResource1。
    #[save(4)]
    DxgiResource,
    /// 資源と見え方の IDXGISurface2。
    #[save(5)]
    DxgiSurface,
    /// 文脈の ID3DUserDefinedAnnotation。
    #[save(6)]
    Annotation,
    /// バッファの ID3D10Buffer。
    #[save(7)]
    D3d10Buffer,
    /// 条件にも使える問い合わせの ID3D11Query1 (主な面は ID3D11Predicate)。
    #[save(8)]
    Query1,
    /// Direct3D 10 の装置の ID3D10Device1 (主な面は ID3D11Device3)。
    #[save(9)]
    Device10,
    /// 装置と文脈の ID3D10Multithread。
    #[save(10)]
    Multithread,
    /// 1D のテクスチャの ID3D10Texture1D。
    #[save(11)]
    D3d10Line,
    /// 2D のテクスチャの ID3D10Texture2D。
    #[save(12)]
    D3d10Plane,
    /// 3D のテクスチャの ID3D10Texture3D。
    #[save(13)]
    D3d10Volume,
    /// シェーダの資源の見え方の ID3D10ShaderResourceView1。
    #[save(14)]
    D3d10ShaderView,
    /// 描く先の見え方の ID3D10RenderTargetView。
    #[save(15)]
    D3d10TargetView,
    /// 深さの見え方の ID3D10DepthStencilView。
    #[save(16)]
    D3d10DepthView,
    /// 混ぜ方の状態の ID3D10BlendState1。
    #[save(17)]
    D3d10Blend,
    /// 深さとステンシルの状態の ID3D10DepthStencilState。
    #[save(18)]
    D3d10Depth,
    /// 塗り方の状態の ID3D10RasterizerState。
    #[save(19)]
    D3d10Raster,
    /// 標本の取り方の状態の ID3D10SamplerState。
    #[save(20)]
    D3d10Sampler,
    /// 頂点シェーダの ID3D10VertexShader。
    #[save(21)]
    D3d10VertexShader,
    /// ジオメトリシェーダの ID3D10GeometryShader。
    #[save(22)]
    D3d10GeometryShader,
    /// ピクセルシェーダの ID3D10PixelShader。
    #[save(23)]
    D3d10PixelShader,
    /// 頂点の並びの ID3D10InputLayout。
    #[save(24)]
    D3d10Layout,
    /// 問い合わせと条件の ID3D10Query (ID3D10Predicate と同じ並び)。
    #[save(25)]
    D3d10Query,
    /// 錠付きの資源の IDXGIKeyedMutex。
    #[save(26)]
    KeyedMutex,
}

#[cfg(test)]
mod tests;
