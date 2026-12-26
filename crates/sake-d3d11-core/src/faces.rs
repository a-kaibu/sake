//! ゲストに見せる面と、QueryInterface の答え。

use super::dxbc::Stage;
use super::states::Class;
use super::view::Role;
use sake_save::Save;

/// IID の 16 バイトの名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Iid {
    /// IUnknown。
    Unknown,
    /// IDXGIObject。
    DxgiObject,
    /// IDXGIDeviceSubObject。
    DxgiDeviceSubObject,
    /// IDXGIFactory。
    DxgiFactory,
    /// IDXGIFactory1。
    DxgiFactory1,
    /// IDXGIFactory2。
    DxgiFactory2,
    /// IDXGIAdapter。
    DxgiAdapter,
    /// IDXGIAdapter1。
    DxgiAdapter1,
    /// IDXGIAdapter2。
    DxgiAdapter2,
    /// IDXGIOutput。
    DxgiOutput,
    /// IDXGISwapChain。
    DxgiSwapChain,
    /// IDXGISwapChain1。
    DxgiSwapChain1,
    /// IDXGISwapChain2。
    DxgiSwapChain2,
    /// IDXGISwapChain3。
    DxgiSwapChain3,
    /// IDXGIDevice。
    DxgiDevice,
    /// IDXGIDevice1。
    DxgiDevice1,
    /// IDXGIDevice2。
    DxgiDevice2,
    /// IDXGIDevice3。
    DxgiDevice3,
    /// IDXGIResource。
    DxgiResource,
    /// IDXGIResource1。
    DxgiResource1,
    /// IDXGISurface。
    DxgiSurface,
    /// IDXGISurface1。
    DxgiSurface1,
    /// IDXGISurface2。
    DxgiSurface2,
    /// ID3D11Device。
    Device,
    /// ID3D11Device1。
    Device1,
    /// ID3D11Device2。
    Device2,
    /// ID3D11Device3。
    Device3,
    /// ID3D11DeviceContext。
    DeviceContext,
    /// ID3D11DeviceContext1。
    DeviceContext1,
    /// ID3D11DeviceContext2。
    DeviceContext2,
    /// ID3DUserDefinedAnnotation。
    Annotation,
    /// ID3D11DeviceChild。
    DeviceChild,
    /// ID3D11Resource。
    Resource,
    /// ID3D11Buffer。
    Buffer,
    /// ID3D10Buffer。
    D3d10Buffer,
    /// ID3D10DeviceChild。
    DeviceChild10,
    /// ID3D10Resource。
    Resource10,
    /// ID3D10Texture1D。
    Texture1D10,
    /// ID3D10Texture2D。
    Texture2D10,
    /// ID3D10Texture3D。
    Texture3D10,
    /// ID3D10View。
    View10,
    /// ID3D10ShaderResourceView。
    ShaderResourceView10,
    /// ID3D10ShaderResourceView1。
    ShaderResourceView10_1,
    /// ID3D10RenderTargetView。
    RenderTargetView10,
    /// ID3D10DepthStencilView。
    DepthStencilView10,
    /// ID3D10BlendState。
    BlendState10,
    /// ID3D10BlendState1。
    BlendState10_1,
    /// ID3D10DepthStencilState。
    DepthStencilState10,
    /// ID3D10RasterizerState。
    RasterizerState10,
    /// ID3D10SamplerState。
    SamplerState10,
    /// ID3D10VertexShader。
    VertexShader10,
    /// ID3D10GeometryShader。
    GeometryShader10,
    /// ID3D10PixelShader。
    PixelShader10,
    /// ID3D10InputLayout。
    InputLayout10,
    /// ID3D10Asynchronous。
    Asynchronous10,
    /// ID3D10Query。
    Query10,
    /// ID3D10Predicate。
    Predicate10,
    /// ID3D11Texture1D。
    Texture1D,
    /// ID3D11Texture2D。
    Texture2D,
    /// ID3D11Texture2D1。
    Texture2D1,
    /// ID3D11Texture3D。
    Texture3D,
    /// ID3D11Texture3D1。
    Texture3D1,
    /// ID3D11View。
    View,
    /// ID3D11ShaderResourceView。
    ShaderResourceView,
    /// ID3D11ShaderResourceView1。
    ShaderResourceView1,
    /// ID3D11RenderTargetView。
    RenderTargetView,
    /// ID3D11RenderTargetView1。
    RenderTargetView1,
    /// ID3D11DepthStencilView。
    DepthStencilView,
    /// ID3D11UnorderedAccessView。
    UnorderedAccessView,
    /// ID3D11BlendState。
    BlendState,
    /// ID3D11BlendState1。
    BlendState1,
    /// ID3D11RasterizerState。
    RasterizerState,
    /// ID3D11RasterizerState1。
    RasterizerState1,
    /// ID3D11RasterizerState2。
    RasterizerState2,
    /// ID3D11DepthStencilState。
    DepthStencilState,
    /// ID3D11SamplerState。
    SamplerState,
    /// ID3D11Asynchronous。
    Asynchronous,
    /// ID3D11Query。
    Query,
    /// ID3D11Query1。
    Query1,
    /// ID3D11Predicate。
    Predicate,
    /// ID3D11InputLayout。
    InputLayout,
    /// ID3D11CommandList。
    CommandList,
    /// ID3DDeviceContextState。
    ContextState,
    /// ID3D11ClassLinkage。
    ClassLinkage,
    /// ID3D11ClassInstance。
    ClassInstance,
    /// ID3D11VertexShader。
    VertexShader,
    /// ID3D11PixelShader。
    PixelShader,
    /// ID3D11GeometryShader。
    GeometryShader,
    /// ID3D11HullShader。
    HullShader,
    /// ID3D11DomainShader。
    DomainShader,
    /// ID3D11ComputeShader。
    ComputeShader,
    /// Direct3D 11 の装置の子が別の面で答える、バッファの他の Direct3D 10 のインターフェイス。
    Direct3d10,
    /// ID3D10Device。
    Device10,
    /// ID3D10Device1。
    Device10_1,
    /// ID3D10Multithread。
    Multithread,
    /// Windows 10 以後に足されたインターフェイス (guest の試験で測っていない)。
    Later,
}

impl Face {
    /// 種類 `class` の状態の D3D10 の面。
    ///
    /// # 契約
    /// - 後: 混ぜ方は ID3D10BlendState と ID3D10BlendState1 の一つの面 @test(tests::states_answer_direct3d_10_with_one_face_per_kind)
    ///
    /// 篩型で絞らない: どの種類でも (全ての値で定まる)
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
}

/// QueryInterface の答えを決める、オブジェクトの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Shape {
    /// CreateDXGIFactory の工場。
    Factory,
    /// CreateDXGIFactory1 の工場。
    Factory1,
    /// アダプタ。
    Adapter,
    /// 出力。
    Output,
    /// 画面へ出す鎖。
    SwapChain,
    /// 装置。
    Device {
        /// D3D10CreateDevice で作り ID3D10Device に答えるか。
        ten: bool,
        /// ID3D10Multithread に答えるか (SINGLETHREADED の旗が無い)。
        multithread: bool,
    },
    /// 直ちの文脈。
    Context {
        /// ID3D10Multithread に答えるか。
        multithread: bool,
    },
    /// バッファ。
    Buffer {
        /// 構造の並び (D3D11_RESOURCE_MISC_BUFFER_STRUCTURED) で、D3D10 の面に答えないか。
        structured: bool,
    },
    /// 番が一つの 1D のテクスチャ。
    Line,
    /// 番が二つ以上の 1D のテクスチャ。
    Lines,
    /// 番が一つの 2D のテクスチャ。
    Plane,
    /// 番が二つ以上の 2D のテクスチャ。
    Planes,
    /// 3D のテクスチャ。
    Volume,
    /// 見え方。
    View(
        Role,
        /// D3D10 の面に答えるか ([`super::view::View::legacy`])。
        bool,
    ),
    /// 状態の物。
    State(Class),
    /// 問い合わせ。
    Query {
        /// ID3D11Predicate にも答えるか。
        predicate: bool,
        /// D3D10_QUERY にある種類で、D3D10 の面に答えるか。
        legacy: bool,
    },
    /// シェーダ。
    Shader(Stage),
    /// 頂点の並び。
    Layout,
    /// コマンドリスト。
    CommandList,
    /// 装置の状態の物。
    ContextState,
    /// クラスの結び付き。
    ClassLinkage,
    /// クラスのインスタンス。
    ClassInstance,
}

impl Shape {
    /// `iid` に答える面。
    ///
    /// # 契約
    /// - 拒む: 答えないインターフェイスは `None`
    /// - 後: D3D10 の装置は ID3D10Device と ID3D10Device1 に同じ面で、SINGLETHREADED でない装置と文脈は ID3D10Multithread に答える @test(sake::guests d3d10make::the_default_host_matches_windows)
    /// - 後: 実機の答える面。どの形も IUnknown に答え、DXGI のオブジェクトの IUnknown は主な面、Direct3D 11 のオブジェクトの IUnknown は別の面 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests dxgifirst::the_default_host_matches_windows) @kani(dxgi_every_object_is_an_unknown)
    #[must_use]
    pub const fn answer(self, iid: Iid) -> Option<Face> {
        let dxgi = matches!(self, Shape::Factory | Shape::Factory1 | Shape::Adapter | Shape::Output | Shape::SwapChain);
        if matches!(iid, Iid::Unknown) && !dxgi {
            return Some(Face::Unknown);
        }
        match (self, iid) {
            (Shape::Factory | Shape::Factory1, Iid::Unknown | Iid::DxgiObject | Iid::DxgiFactory | Iid::DxgiFactory2)
            | (Shape::Factory1, Iid::DxgiFactory1)
            | (Shape::Adapter, Iid::Unknown | Iid::DxgiObject | Iid::DxgiAdapter | Iid::DxgiAdapter1 | Iid::DxgiAdapter2)
            | (Shape::Output, Iid::Unknown | Iid::DxgiObject | Iid::DxgiOutput)
            | (
                Shape::SwapChain,
                Iid::Unknown | Iid::DxgiObject | Iid::DxgiDeviceSubObject | Iid::DxgiSwapChain | Iid::DxgiSwapChain1 | Iid::DxgiSwapChain2 | Iid::DxgiSwapChain3,
            )
            | (Shape::Device { .. }, Iid::Device | Iid::Device1 | Iid::Device2 | Iid::Device3)
            | (Shape::Context { .. }, Iid::DeviceContext | Iid::DeviceContext1 | Iid::DeviceContext2 | Iid::DeviceChild)
            | (Shape::Query { .. }, Iid::Asynchronous | Iid::Query)
            | (Shape::Query { predicate: false, .. }, Iid::Query1)
            | (Shape::Query { predicate: true, .. }, Iid::Predicate)
            | (Shape::Shader(Stage::Vertex), Iid::VertexShader)
            | (Shape::Shader(Stage::Pixel), Iid::PixelShader)
            | (Shape::Shader(Stage::Geometry), Iid::GeometryShader)
            | (Shape::Shader(Stage::Hull), Iid::HullShader)
            | (Shape::Shader(Stage::Domain), Iid::DomainShader)
            | (Shape::Shader(Stage::Compute), Iid::ComputeShader)
            | (Shape::Layout, Iid::InputLayout)
            | (Shape::CommandList, Iid::CommandList | Iid::DeviceChild)
            | (Shape::ContextState, Iid::ContextState | Iid::DeviceChild)
            | (Shape::ClassLinkage, Iid::ClassLinkage)
            | (Shape::ClassInstance, Iid::ClassInstance) => Some(Face::Main),
            (Shape::Device { .. }, Iid::DxgiObject | Iid::DxgiDevice | Iid::DxgiDevice1 | Iid::DxgiDevice2 | Iid::DxgiDevice3) => Some(Face::DxgiDevice),
            (Shape::Context { .. }, Iid::Annotation) => Some(Face::Annotation),
            (Shape::Device { ten: true, .. }, Iid::Device10 | Iid::Device10_1) => Some(Face::Device10),
            (Shape::Device { multithread: true, .. } | Shape::Context { multithread: true }, Iid::Multithread) => Some(Face::Multithread),
            (Shape::Query { predicate: true, .. }, Iid::Query1) => Some(Face::Query1),
            (Shape::Factory | Shape::Factory1 | Shape::Adapter | Shape::Output | Shape::SwapChain | Shape::Device { .. } | Shape::Context { .. }, _) => None,
            (_, Iid::DeviceChild) => Some(Face::Main),
            (Shape::Buffer { .. } | Shape::Line | Shape::Lines | Shape::Plane | Shape::Planes | Shape::Volume, _) => self.resource_answer(iid),
            (Shape::View(role, true), Iid::View10 | Iid::DeviceChild10)
            | (Shape::View(role @ Role::Shader, true), Iid::ShaderResourceView10 | Iid::ShaderResourceView10_1)
            | (Shape::View(role @ Role::Target, true), Iid::RenderTargetView10)
            | (Shape::View(role @ Role::Depth, true), Iid::DepthStencilView10) => Self::legacy_view(role),
            (Shape::View(role, _), _) => match (role, iid) {
                (_, Iid::View)
                | (Role::Shader, Iid::ShaderResourceView | Iid::ShaderResourceView1)
                | (Role::Target, Iid::RenderTargetView | Iid::RenderTargetView1)
                | (Role::Depth, Iid::DepthStencilView)
                | (Role::Unordered, Iid::UnorderedAccessView) => Some(Face::Main),
                (Role::Shader, Iid::DxgiObject | Iid::DxgiDeviceSubObject | Iid::DxgiSurface) => Some(Face::DxgiSurface),
                _ => None,
            },
            (Shape::Shader(Stage::Vertex), Iid::DeviceChild10 | Iid::VertexShader10) => Some(Face::D3d10VertexShader),
            (Shape::Shader(Stage::Geometry), Iid::DeviceChild10 | Iid::GeometryShader10) => Some(Face::D3d10GeometryShader),
            (Shape::Shader(Stage::Pixel), Iid::DeviceChild10 | Iid::PixelShader10) => Some(Face::D3d10PixelShader),
            (Shape::Layout, Iid::DeviceChild10 | Iid::InputLayout10) => Some(Face::D3d10Layout),
            (Shape::Query { legacy: true, .. }, Iid::DeviceChild10 | Iid::Asynchronous10 | Iid::Query10) | (Shape::Query { legacy: true, predicate: true }, Iid::Predicate10) => Some(Face::D3d10Query),
            (Shape::State(class @ Class::Blend), Iid::DeviceChild10 | Iid::BlendState10 | Iid::BlendState10_1)
            | (Shape::State(class @ Class::Depth), Iid::DeviceChild10 | Iid::DepthStencilState10)
            | (Shape::State(class @ Class::Raster), Iid::DeviceChild10 | Iid::RasterizerState10)
            | (Shape::State(class @ Class::Sampler), Iid::DeviceChild10 | Iid::SamplerState10) => Some(Face::legacy_state(class)),
            (Shape::State(class), _) => match (class, iid) {
                (Class::Blend, Iid::BlendState | Iid::BlendState1)
                | (Class::Depth, Iid::DepthStencilState)
                | (Class::Raster, Iid::RasterizerState | Iid::RasterizerState1 | Iid::RasterizerState2)
                | (Class::Sampler, Iid::SamplerState) => Some(Face::Main),
                _ => None,
            },
            (Shape::Query { .. } | Shape::Shader(_) | Shape::Layout | Shape::CommandList | Shape::ContextState | Shape::ClassLinkage | Shape::ClassInstance, _) => None,
        }
    }

    /// 種類 `role` の見え方の D3D10 の面。
    ///
    /// # 契約
    /// - 後: 順番の無い見え方には無い @test(tests::resources_answer_direct3d_10_and_other_children_are_not_ported)
    const fn legacy_view(role: Role) -> Option<Face> {
        match role {
            Role::Shader => Some(Face::D3d10ShaderView),
            Role::Target => Some(Face::D3d10TargetView),
            Role::Depth => Some(Face::D3d10DepthView),
            Role::Unordered => None,
        }
    }

    /// `iid` に答えることは分かっていて、その面がまだ sake に無いか。
    ///
    /// # 契約
    /// - 後: D3D10 に無い段のシェーダと、D3D10 に無い種類の問い合わせの ID3D10DeviceChild は true @test(tests::resources_answer_direct3d_10_and_other_children_are_not_ported)
    ///
    /// 篩型で絞らない: どの形とどの IID でも (全ての値で定まる)
    #[must_use]
    pub const fn unported(self, iid: Iid) -> bool {
        matches!((self, iid), (Shape::Query { legacy: false, .. } | Shape::Shader(Stage::Hull | Stage::Domain | Stage::Compute), Iid::DeviceChild10))
    }

    /// 資源の、`iid` に答える面 (IUnknown と ID3D11DeviceChild を除く)。
    ///
    /// # 契約
    /// - 前: 自分は資源の形 @caller
    /// - 拒む: 答えないインターフェイスは `None`
    /// - 後: DXGI の面は資源の面、番が一つの 1D と 2D のテクスチャとバッファは IDXGISurface2 までの面も持つ @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows)
    const fn resource_answer(self, iid: Iid) -> Option<Face> {
        match (self, iid) {
            (_, Iid::Resource)
            | (Shape::Buffer { .. }, Iid::Buffer)
            | (Shape::Line | Shape::Lines, Iid::Texture1D)
            | (Shape::Plane | Shape::Planes, Iid::Texture2D | Iid::Texture2D1)
            | (Shape::Volume, Iid::Texture3D | Iid::Texture3D1) => Some(Face::Main),
            (_, Iid::DxgiObject | Iid::DxgiDeviceSubObject | Iid::DxgiResource | Iid::DxgiResource1) => Some(Face::DxgiResource),
            (Shape::Buffer { .. } | Shape::Line | Shape::Plane, Iid::DxgiSurface | Iid::DxgiSurface1 | Iid::DxgiSurface2) => Some(Face::DxgiSurface),
            (Shape::Buffer { structured: false }, Iid::DeviceChild10 | Iid::Resource10 | Iid::D3d10Buffer) => Some(Face::D3d10Buffer),
            (Shape::Line | Shape::Lines, Iid::DeviceChild10 | Iid::Resource10 | Iid::Texture1D10) => Some(Face::D3d10Line),
            (Shape::Plane | Shape::Planes, Iid::DeviceChild10 | Iid::Resource10 | Iid::Texture2D10) => Some(Face::D3d10Plane),
            (Shape::Volume, Iid::DeviceChild10 | Iid::Resource10 | Iid::Texture3D10) => Some(Face::D3d10Volume),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
