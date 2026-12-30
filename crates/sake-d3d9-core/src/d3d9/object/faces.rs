//! 物の種類の COM のインターフェイスと、その番号。

use crate::common::Guid;

/// COM のインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComKind {
    /// IDirect3D9。
    Factory,
    /// IDirect3DDevice9。
    Device,
    /// IDirect3DSurface9。
    Surface,
    /// IDirect3DTexture9。
    Texture,
    /// IDirect3DCubeTexture9。
    CubeTexture,
    /// IDirect3DVertexBuffer9。
    VertexBuffer,
    /// IDirect3DIndexBuffer9。
    IndexBuffer,
    /// IDirect3DVertexDeclaration9。
    Declaration,
    /// IDirect3DVertexShader9。
    VertexShader,
    /// IDirect3DPixelShader9。
    PixelShader,
    /// シェーダーの検査器。
    Validator,
    /// IDirect3DStateBlock9。
    StateBlock,
    /// IDirect3DSwapChain9。
    SwapChain,
    /// IDirect3DQuery9。
    Query,
    /// IDirect3DVolumeTexture9。
    VolumeTexture,
    /// IDirect3DVolume9。
    Volume,
}

/// IDirect3DResource9 の番号。
const IID_RESOURCE: Guid = [0x05EE_C05D, 0x4362_8F7D, 0xBAD1_99B9, 0x04C7_57F3];
/// IDirect3DBaseTexture9 の番号。
const IID_BASE_TEXTURE: Guid = [0x580C_A87E, 0x4D54_1D3C, 0xD3B7_1D99, 0xCE98_C2E3];

impl ComKind {
    /// この種類が QueryInterface で渡すインターフェイスの、IUnknown の他の番号。
    ///
    /// # 契約
    /// - 拒む: 番号を測っていない種類なら `None`
    /// - 後: 自分のインターフェイスと、親のインターフェイス @test(tests::identities_include_the_parents) @test(sake::guests d3d9own::the_default_host_matches_windows)
    #[must_use]
    pub const fn identities(self) -> Option<&'static [Guid]> {
        match self {
            ComKind::Factory => Some(&[[0x81BD_CBCA, 0x426D_64D4, 0x01AD_8DAE, 0x5C27_F447]]),
            ComKind::Device => Some(&[[0xD022_3B96, 0x43FD_BF7A, 0x3BA4_BD92, 0xEBB9_820D]]),
            ComKind::Surface => Some(&[[0x0CFB_AF3A, 0x429A_9FF6, 0x79A2_B399, 0x9BB8_F86A]]),
            ComKind::Texture => Some(&[[0x85C3_1227, 0x4F00_3DE5, 0x1AF1_3A9B, 0xB518_8CC3], IID_BASE_TEXTURE, IID_RESOURCE]),
            ComKind::CubeTexture => Some(&[[0xFFF3_2F81, 0x473A_D953, 0xD693_2392, 0x3FA9_AB52], IID_BASE_TEXTURE, IID_RESOURCE]),
            ComKind::VolumeTexture => Some(&[[0x2518_526C, 0x4111_E789, 0xEF47_B9A7, 0xE613_8D32], IID_BASE_TEXTURE, IID_RESOURCE]),
            ComKind::Volume => Some(&[[0x24F4_16E6, 0x4AA7_1F67, 0x3FD3_8EB8, 0xA128_316F]]),
            ComKind::VertexBuffer => Some(&[[0xB64B_B1B5, 0x4DF6_FD70, 0xD019_91BF, 0xE355_24A1], IID_RESOURCE]),
            ComKind::IndexBuffer => Some(&[[0x7C9D_D65E, 0x4529_D3F7, 0x5878_EEAC, 0x35DE_AC30], IID_RESOURCE]),
            ComKind::Declaration => Some(&[[0xDD13_C59C, 0x4098_36FA, 0xEDC7_FBA8, 0x4685_DC39]]),
            ComKind::SwapChain => Some(&[[0x7949_50F2, 0x458A_ADFC, 0xA110_5E90, 0x3B50_0B0B]]),
            ComKind::Query => Some(&[[0xD977_1460, 0x4F26_A695, 0xB827_D3BB, 0xCC41_B540]]),
            ComKind::VertexShader | ComKind::PixelShader | ComKind::Validator | ComKind::StateBlock => None,
        }
    }
}
