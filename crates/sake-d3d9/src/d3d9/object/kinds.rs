//! 物の種類と COM のインターフェイス。

use super::*;

/// COM のインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::d3d9) enum ComKind {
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

impl ComKind {
    /// 関数の表。作る所は表を選ばない。
    ///
    /// # 契約
    /// - 後: インターフェイスの表 @test(sake::guests d3d9init::the_default_host_matches_windows)
    pub(in crate::d3d9) const fn interface(self) -> &'static Interface {
        match self {
            ComKind::Factory => &vtables::IDIRECT3D9,
            ComKind::Device => &vtables::IDIRECT3DDEVICE9,
            ComKind::Surface => &vtables::IDIRECT3DSURFACE9,
            ComKind::Texture => &vtables::IDIRECT3DTEXTURE9,
            ComKind::CubeTexture => &vtables::IDIRECT3DCUBETEXTURE9,
            ComKind::VertexBuffer => &vtables::IDIRECT3DVERTEXBUFFER9,
            ComKind::IndexBuffer => &vtables::IDIRECT3DINDEXBUFFER9,
            ComKind::Declaration => &vtables::IDIRECT3DVERTEXDECLARATION9,
            ComKind::VertexShader => &vtables::IDIRECT3DVERTEXSHADER9,
            ComKind::PixelShader => &vtables::IDIRECT3DPIXELSHADER9,
            ComKind::Validator => &vtables::IDIRECT3DSHADERVALIDATOR9,
            ComKind::StateBlock => &vtables::IDIRECT3DSTATEBLOCK9,
            ComKind::SwapChain => &vtables::IDIRECT3DSWAPCHAIN9,
            ComKind::Query => &vtables::IDIRECT3DQUERY9,
            ComKind::VolumeTexture => &vtables::IDIRECT3DVOLUMETEXTURE9,
            ComKind::Volume => &vtables::IDIRECT3DVOLUME9,
        }
    }
}

impl Kind {
    /// この種類のオブジェクトのインターフェイス。
    ///
    /// # 契約
    /// - 後: 種類がただ一つに決めるインターフェイス @kani(d3d9_kind_interfaces) @test(sake::guests d3d9init::the_default_host_matches_windows)
    pub(in crate::d3d9) const fn com_kind(&self) -> ComKind {
        match self {
            Kind::Factory => ComKind::Factory,
            Kind::Device(_) => ComKind::Device,
            Kind::Surface(_) => ComKind::Surface,
            Kind::Texture(Texture { form: Form::Flat, .. }) => ComKind::Texture,
            Kind::Texture(Texture { form: Form::Cube, .. }) => ComKind::CubeTexture,
            Kind::VertexBuffer(_) => ComKind::VertexBuffer,
            Kind::IndexBuffer(_) => ComKind::IndexBuffer,
            Kind::Declaration(_) => ComKind::Declaration,
            Kind::Shader(shader) => match shader.stage {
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
    pub(super) const fn owner(&self) -> Option<u32> {
        match self {
            Kind::Factory | Kind::Validator(_) | Kind::Surface(Surface::Level { .. }) | Kind::Volume(_) => None,
            Kind::Device(device) => Some(device.factory),
            Kind::Texture(texture) => Some(texture.device),
            Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => Some(buffer.device),
            Kind::Surface(Surface::Back { device, .. } | Surface::Own { device, .. }) => Some(*device),
            Kind::Declaration(declaration) => Some(declaration.device),
            Kind::StateBlock(block) => Some(block.device),
            Kind::SwapChain(chain) => Some(chain.device),
            Kind::Query(query) => Some(query.device),
            Kind::Shader(shader) => Some(shader.device),
        }
    }

    /// 装置の作った物としての、Reset から見た種類。装置の作った物でなければ `None`。
    pub(super) fn held(&self, implicit: bool) -> Option<Held> {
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

    /// 参照を数えるときの、他のオブジェクトとのつながり。
    pub(super) const fn link(&self) -> Link {
        match (self, self.owner()) {
            (Kind::Surface(Surface::Level { texture, .. }) | Kind::Volume(VolumeLevel { texture, .. }), _) => Link::Part(*texture),
            (_, Some(owner)) => Link::Owned(owner),
            (_, None) => Link::Alone,
        }
    }
}
