//! 型の種類を表す字。
use super::*;

impl Class {
    /// 置き場所の文字。置き場所の無い物なら無い。
    ///
    /// # 契約
    /// - 拒む: 置き場所の無い物なら `None`
    /// - 後: 置き場所の文字 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Option<u8>)]
    pub(crate) const fn letter(self) -> Option<u8> {
        match self {
            Self::Sampler
            | Self::Comparison
            | Self::Sampler1
            | Self::Sampler2
            | Self::Sampler3
            | Self::SamplerCube => Some(b's'),
            Self::Append
            | Self::Consume
            | Self::RwBuffer
            | Self::RwBytes
            | Self::RwStructured
            | Self::RwTexture1
            | Self::RwTexture1Array
            | Self::RwTexture2
            | Self::RwTexture2Array
            | Self::RwTexture3
            | Self::RovBuffer
            | Self::RovBytes
            | Self::RovStructured
            | Self::RovTexture1
            | Self::RovTexture1Array
            | Self::RovTexture2
            | Self::RovTexture2Array
            | Self::RovTexture3 => Some(b'u'),
            Self::Buffer
            | Self::Bytes
            | Self::Structured
            | Self::Texture1
            | Self::Texture1Array
            | Self::Texture2
            | Self::Texture2Array
            | Self::Texture2Ms
            | Self::Texture2MsArray
            | Self::Texture3
            | Self::Cube
            | Self::CubeArray
            | Self::Texture => Some(b't'),
            Self::InputPatch
            | Self::OutputPatch
            | Self::Points
            | Self::Lines
            | Self::Triangles
            | Self::Blend
            | Self::Depth
            | Self::Raster
            | Self::Vertex
            | Self::Pixel
            | Self::Geometry
            | Self::Hull
            | Self::Domain
            | Self::Compute
            | Self::Target
            | Self::DepthView
            | Self::StateBlock => None,
        }
    }
}
