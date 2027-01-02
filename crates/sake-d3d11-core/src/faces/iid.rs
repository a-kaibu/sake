//! 問い合わせるインターフェイスの番号。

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
    /// IDXGIFactory3。
    DxgiFactory3,
    /// IDXGIFactory4。
    DxgiFactory4,
    /// IDXGIFactory5。
    DxgiFactory5,
    /// IDXGIFactory6。
    DxgiFactory6,
    /// IDXGIAdapter。
    DxgiAdapter,
    /// IDXGIAdapter1。
    DxgiAdapter1,
    /// IDXGIAdapter2。
    DxgiAdapter2,
    /// IDXGIAdapter3。
    DxgiAdapter3,
    /// IDXGIAdapter4。
    DxgiAdapter4,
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
    /// IDXGIKeyedMutex。
    DxgiKeyedMutex,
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
    /// ID3D11UnorderedAccessView1。
    UnorderedAccessView1,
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
