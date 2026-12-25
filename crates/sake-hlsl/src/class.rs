//! 物 (テクスチャ・標本の取り方・バッファー・シェーダーなど) の種類。

/// 物の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Class {
    /// Buffer
    Buffer,
    /// ByteAddressBuffer
    Bytes,
    /// StructuredBuffer
    Structured,
    /// AppendStructuredBuffer
    Append,
    /// ConsumeStructuredBuffer
    Consume,
    /// RWBuffer
    RwBuffer,
    /// RWByteAddressBuffer
    RwBytes,
    /// RWStructuredBuffer
    RwStructured,
    /// Texture1D
    Texture1,
    /// Texture1DArray
    Texture1Array,
    /// Texture2D
    Texture2,
    /// Texture2DArray
    Texture2Array,
    /// Texture2DMS
    Texture2Ms,
    /// Texture2DMSArray
    Texture2MsArray,
    /// Texture3D
    Texture3,
    /// TextureCube
    Cube,
    /// TextureCubeArray
    CubeArray,
    /// RWTexture1D
    RwTexture1,
    /// RWTexture1DArray
    RwTexture1Array,
    /// RWTexture2D
    RwTexture2,
    /// RWTexture2DArray
    RwTexture2Array,
    /// RWTexture3D
    RwTexture3,
    /// RasterizerOrderedBuffer
    RovBuffer,
    /// RasterizerOrderedByteAddressBuffer
    RovBytes,
    /// RasterizerOrderedStructuredBuffer
    RovStructured,
    /// RasterizerOrderedTexture1D
    RovTexture1,
    /// RasterizerOrderedTexture1DArray
    RovTexture1Array,
    /// RasterizerOrderedTexture2D
    RovTexture2,
    /// RasterizerOrderedTexture2DArray
    RovTexture2Array,
    /// RasterizerOrderedTexture3D
    RovTexture3,
    /// texture
    Texture,
    /// SamplerState
    Sampler,
    /// SamplerComparisonState
    Comparison,
    /// sampler1D
    Sampler1,
    /// sampler2D
    Sampler2,
    /// sampler3D
    Sampler3,
    /// samplerCUBE
    SamplerCube,
    /// InputPatch
    InputPatch,
    /// OutputPatch
    OutputPatch,
    /// PointStream
    Points,
    /// LineStream
    Lines,
    /// TriangleStream
    Triangles,
    /// BlendState
    Blend,
    /// DepthStencilState
    Depth,
    /// RasterizerState
    Raster,
    /// VertexShader
    Vertex,
    /// PixelShader
    Pixel,
    /// GeometryShader
    Geometry,
    /// HullShader
    Hull,
    /// DomainShader
    Domain,
    /// ComputeShader
    Compute,
    /// RenderTargetView
    Target,
    /// DepthStencilView
    DepthView,
    /// stateblock
    StateBlock,
}

impl Class {
    /// 置き場所の文字。置き場所の無い物なら無い。
    ///
    /// # 契約
    /// - 拒む: 置き場所の無い物なら `None`
    /// - 後: 置き場所の文字 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> Option<u8>)]
    pub(super) const fn letter(self) -> Option<u8> {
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

    /// 誤りの文での名前。
    ///
    /// # 契約
    /// - 後: 誤りの文での名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> &str)]
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Buffer => "Buffer",
            Self::Bytes => "ByteAddressBuffer",
            Self::Structured => "StructuredBuffer",
            Self::Append => "AppendStructuredBuffer",
            Self::Consume => "ConsumeStructuredBuffer",
            Self::RwBuffer => "RWBuffer",
            Self::RwBytes => "RWByteAddressBuffer",
            Self::RwStructured => "RWStructuredBuffer",
            Self::Texture1 => "Texture1D",
            Self::Texture1Array => "Texture1DArray",
            Self::Texture2 => "Texture2D",
            Self::Texture2Array => "Texture2DArray",
            Self::Texture2Ms => "Texture2DMS",
            Self::Texture2MsArray => "Texture2DArrayMS",
            Self::Texture3 => "Texture3D",
            Self::Cube => "TextureCube",
            Self::CubeArray => "TextureCubeArray",
            Self::RwTexture1 => "RWTexture1D",
            Self::RwTexture1Array => "RWTexture1DArray",
            Self::RwTexture2 => "RWTexture2D",
            Self::RwTexture2Array => "RWTexture2DArray",
            Self::RwTexture3 => "RWTexture3D",
            Self::RovBuffer => "RasterizerOrderedBuffer",
            Self::RovBytes => "RasterizerOrderedByteAddressBuffer",
            Self::RovStructured => "RasterizerOrderedStructuredBuffer",
            Self::RovTexture1 => "RasterizerOrderedTexture1D",
            Self::RovTexture1Array => "RasterizerOrderedTexture1DArray",
            Self::RovTexture2 => "RasterizerOrderedTexture2D",
            Self::RovTexture2Array => "RasterizerOrderedTexture2DArray",
            Self::RovTexture3 => "RasterizerOrderedTexture3D",
            Self::Texture => "texture",
            Self::Sampler => "SamplerState",
            Self::Comparison => "SamplerComparisonState",
            Self::Sampler1 => "sampler1D",
            Self::Sampler2 => "sampler2D",
            Self::Sampler3 => "sampler3D",
            Self::SamplerCube => "samplerCUBE",
            Self::InputPatch => "InputPatch",
            Self::OutputPatch => "OutputPatch",
            Self::Points => "PointStream",
            Self::Lines => "LineStream",
            Self::Triangles => "TriangleStream",
            Self::Blend => "Blend",
            Self::Depth => "DepthStencil",
            Self::Raster => "Rasterizer",
            Self::Vertex => "VertexShader",
            Self::Pixel => "PixelShader",
            Self::Geometry => "GeometryShader",
            Self::Hull => "HullShader",
            Self::Domain => "DomainShader",
            Self::Compute => "ComputeShader",
            Self::Target => "RenderTargetView",
            Self::DepthView => "DepthStencilView",
            Self::StateBlock => "StateBlock",
        }
    }

    /// この種類の物を、種類 `wanted` の変数に置けるか。
    ///
    /// # 契約
    /// - 後: この種類の物を、種類 `wanted` の変数に置けるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self, Self) -> bool)]
    pub(super) fn accepts(self, wanted: Self) -> bool {
        self == wanted || (self == Self::Sampler && matches!(wanted, Self::Sampler1 | Self::Sampler2 | Self::Sampler3 | Self::SamplerCube))
    }

    /// 標本の取り方か。
    ///
    /// # 契約
    /// - 後: 標本の取り方なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn samples(self) -> bool {
        matches!(self, Self::Sampler | Self::Comparison | Self::Sampler1 | Self::Sampler2 | Self::Sampler3 | Self::SamplerCube)
    }

    /// 読むだけの物か。
    ///
    /// # 契約
    /// - 後: 読むだけの物なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn reads(self) -> bool {
        matches!(
            self,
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
                | Self::Texture
        )
    }

    /// 並びの流れか。
    ///
    /// # 契約
    /// - 後: 並びの流れなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn stream(self) -> bool {
        matches!(self, Self::Points | Self::Lines | Self::Triangles)
    }

    /// 効果のファイルだけで使う物か。
    ///
    /// # 契約
    /// - 後: 効果のファイルだけで使う物なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn effect(self) -> bool {
        matches!(
            self,
            Self::Vertex | Self::Pixel | Self::Geometry | Self::Hull | Self::Domain | Self::Compute | Self::Target | Self::DepthView
        )
    }

    /// 書き込める物か。
    ///
    /// # 契約
    /// - 後: 書き込める物なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn writable(self) -> bool {
        matches!(
            self,
            Self::RwBuffer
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
                | Self::RovTexture3
        )
    }
}
