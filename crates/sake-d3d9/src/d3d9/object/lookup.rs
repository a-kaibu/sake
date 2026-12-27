//! 物を番地から探す。

use super::*;

impl D3d9 {
    /// 番地 `this` のオブジェクト。
    pub(in crate::d3d9) fn object(&self, api: &'static str, this: u32) -> Result<&Object, End> {
        self.objects.get(&this).ok_or(unsupported(api, D3d9Case::NotDirect3dObject))
    }

    /// [`D3d9::object`] の書き換えられる形。
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Object, End>)]
    pub(in crate::d3d9) fn object_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Object, End> {
        self.objects.get_mut(&this).ok_or(unsupported(api, D3d9Case::NotDirect3dObject))
    }

    /// 番地 `this` のオブジェクトの種類と状態。
    pub(in crate::d3d9) fn kind(&self, api: &'static str, this: u32) -> Result<&Kind, End> {
        Ok(&self.object(api, this)?.kind)
    }

    /// [`D3d9::kind`] の書き換えられる形。
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Kind, End>)]
    pub(super) fn kind_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Kind, End> {
        Ok(&mut self.object_mut(api, this)?.kind)
    }

    /// `this` が IDirect3D9 であることを確かめる。
    pub(in crate::d3d9) fn factory(&self, api: &'static str, this: u32) -> Result<(), End> {
        if matches!(self.kind(api, this)?, Kind::Factory) { Ok(()) } else { Err(unsupported(api, D3d9Case::NotFactory)) }
    }

    /// 装置 `this` の状態。
    pub(in crate::d3d9) fn device(&self, api: &'static str, this: u32) -> Result<&Device, End> {
        let Kind::Device(device) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotDevice));
        };
        Ok(device)
    }

    /// [`D3d9::device`] の書き換えられる形。
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Device, End>)]
    pub(in crate::d3d9) fn device_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Device, End> {
        let Kind::Device(device) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotDevice));
        };
        Ok(device)
    }

    /// テクスチャ `this` の状態。
    pub(in crate::d3d9) fn texture(&self, api: &'static str, this: u32) -> Result<&Texture, End> {
        let Kind::Texture(texture) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotTexture));
        };
        Ok(texture)
    }

    /// 装置 `device` の写しの元と先のテクスチャ。
    #[flux_rs::spec(fn(&Self, &str, u32, (ComObject, ComObject)) -> Result<(&Texture, &Texture), End>)]
    pub(in crate::d3d9) fn copied_textures(&self, api: &'static str, device: u32, (from, to): (ComObject, ComObject)) -> Result<(&Texture, &Texture), End> {
        self.device(api, device)?;
        Ok((self.texture(api, from.0)?, self.texture(api, to.0)?))
    }

    /// [`D3d9::texture`] の書き換えられる形。
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Texture, End>)]
    pub(in crate::d3d9) fn texture_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Texture, End> {
        let Kind::Texture(texture) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotTexture));
        };
        Ok(texture)
    }

    /// 頂点バッファ `this` の状態。
    pub(in crate::d3d9) fn vertex_buffer(&self, api: &'static str, this: u32) -> Result<&Buffer, End> {
        let Kind::VertexBuffer(buffer) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotVertexBuffer));
        };
        Ok(buffer)
    }

    /// インデックスのバッファ `this` の状態。
    pub(in crate::d3d9) fn index_buffer(&self, api: &'static str, this: u32) -> Result<&Buffer, End> {
        let Kind::IndexBuffer(buffer) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotIndexBuffer));
        };
        Ok(buffer)
    }

    /// 頂点かインデックスのバッファ `this` の種類と状態 (Lock は二つで同じ)。
    pub(in crate::d3d9) fn buffer(&self, api: &'static str, this: u32) -> Result<(ComKind, &Buffer), End> {
        let kind = self.kind(api, this)?;
        let (Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer)) = kind else {
            return Err(unsupported(api, D3d9Case::NotBuffer));
        };
        Ok((kind.com_kind(), buffer))
    }

    /// 状態のブロック `this`。
    pub(in crate::d3d9) fn block(&self, api: &'static str, this: u32) -> Result<&Block, End> {
        let Kind::StateBlock(block) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotStateBlock));
        };
        Ok(block)
    }

    /// [`D3d9::block`] の書き換えられる形。
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Block, End>)]
    pub(in crate::d3d9) fn block_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Block, End> {
        let Kind::StateBlock(block) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotStateBlock));
        };
        Ok(block)
    }

    /// スワップチェーン `this`。
    pub(in crate::d3d9) fn chain(&self, api: &'static str, this: u32) -> Result<&Chain, End> {
        let Kind::SwapChain(chain) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotSwapChain));
        };
        Ok(chain)
    }

    /// 書き換えられるスワップチェーン `this`。
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Chain, End>)]
    pub(in crate::d3d9) fn chain_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Chain, End> {
        let Kind::SwapChain(chain) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotSwapChain));
        };
        Ok(chain)
    }

    /// クエリ `this`。
    ///
    /// # 契約
    /// - 拒む: クエリでなければ `api` の `End`
    /// - 後: 読み出しの借用
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Query, End>)]
    pub(in crate::d3d9) fn query(&self, api: &'static str, this: u32) -> Result<&Query, End> {
        let Kind::Query(query) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotQuery));
        };
        Ok(query)
    }

    /// 書き換えられるクエリ `this`。
    ///
    /// # 契約
    /// - 拒む: クエリでなければ `api` の `End`
    /// - 後: 書き換えの借用
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Query, End>)]
    pub(in crate::d3d9) fn query_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Query, End> {
        let Kind::Query(query) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotQuery));
        };
        Ok(query)
    }

    /// 頂点の宣言 `this`。
    pub(in crate::d3d9) fn declaration(&self, api: &'static str, this: u32) -> Result<&Declaration, End> {
        let Kind::Declaration(declaration) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotDeclaration));
        };
        Ok(declaration)
    }

    /// オブジェクト `this` を作った装置。
    ///
    /// # 契約
    /// - 拒む: 装置の作ったオブジェクトでなければ `End`
    /// - 後: 装置の番地。段の面ならテクスチャを作った装置 @test(sake::guests d3d9own::the_default_host_matches_windows)
    pub(in crate::d3d9) fn maker(&self, api: &'static str, this: u32) -> Result<u32, End> {
        match self.kind(api, self.keeper(this))? {
            Kind::Device(_) => Err(unsupported(api, D3d9Case::NotDirect3dObject)),
            kind @ (Kind::Factory | Kind::Surface(_) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_)) => kind.owner().ok_or(unsupported(api, D3d9Case::NotDirect3dObject)),
        }
    }

    /// 頂点かピクセルのシェーダー `this`。
    pub(in crate::d3d9) fn shader(&self, api: &'static str, this: u32) -> Result<&Shader, End> {
        let Kind::Shader(shader) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotShader));
        };
        Ok(shader)
    }

    /// 検査 `this` の書き換えられる状態。
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Validator, End>)]
    pub(in crate::d3d9) fn validator_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Validator, End> {
        let Kind::Validator(validator) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotValidator));
        };
        Ok(validator)
    }

    /// 面 `this` が一番大きい段の面なら、そのテクスチャと面の番号。
    ///
    /// # 契約
    /// - 拒む: IDirect3DSurface9 でなければ `End`
    /// - 後: テクスチャの 0 番の段の面なら `Some((テクスチャ, 面の番号))`、他の面なら `None` @test(sake::guests d3d9tex::the_default_host_matches_windows)
    pub(in crate::d3d9) fn largest_level(&self, api: &'static str, this: u32) -> Result<Option<(u32, usize)>, End> {
        match self.kind(api, this)? {
            Kind::Surface(Surface::Level { texture, face, level: 0 }) => Ok(Some((*texture, *face))),
            Kind::Surface(Surface::Level { .. } | Surface::Back { .. } | Surface::Own { .. }) => Ok(None),
            Kind::Factory | Kind::Device(_) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => Err(unsupported(api, D3d9Case::NotSurface)),
        }
    }

    /// 装置 `device` の写しの元と先の面の中身。
    #[flux_rs::spec(fn(&Self, &str, u32, (ComObject, ComObject)) -> Result<(&Image, &Image), End>)]
    pub(in crate::d3d9) fn copied_images(&self, api: &'static str, device: u32, (from, to): (ComObject, ComObject)) -> Result<(&Image, &Image), End> {
        self.device(api, device)?;
        Ok((self.image(api, from.0)?, self.image(api, to.0)?))
    }

    /// 面 `this` の中身。テクスチャの段の面はテクスチャの段の中身。
    pub(in crate::d3d9) fn image(&self, api: &'static str, this: u32) -> Result<&Image, End> {
        let Kind::Surface(surface) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotSurface));
        };
        match surface {
            Surface::Back { image, .. } | Surface::Own { image, .. } => Ok(image),
            Surface::Level { texture, face, level } => self.texture(api, *texture)?.image(Place { face: *face, level: *level }).ok_or(state("面の指すテクスチャの段が無い")),
        }
    }

    /// 面 `this` の、写す・塗る方法の規則が見る種類。
    ///
    /// # 契約
    /// - 拒む: IDirect3DSurface9 でなければ `End`
    /// - 後: 画素の置き場所・使い道・持ち主から決まる種類 @test(sake::guests d3d9copy::the_default_host_matches_windows)
    pub(in crate::d3d9) fn class(&self, api: &'static str, this: u32) -> Result<Class, End> {
        let image = self.image(api, this)?;
        Ok(if matches!(image.pixels, Pixels::Depth(_)) {
            Class::Depth
        } else if image.shape.pool != POOL_DEFAULT {
            Class::Memory
        } else if image.shape.usage & USAGE_RENDERTARGET != 0 {
            Class::Target
        } else if self.keeper(this) == this {
            Class::Plain
        } else {
            Class::Texture
        })
    }

    /// [`D3d9::image`] の書き換えられる形。
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Image, End>)]
    pub(in crate::d3d9) fn image_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Image, End> {
        if let Kind::Surface(Surface::Level { texture, face, level }) = self.kind(api, this)? {
            let (texture, place) = (*texture, Place { face: *face, level: *level });
            return self.texture_mut(api, texture)?.image_mut(place).ok_or(state("面の指すテクスチャの段が無い"));
        }
        let Kind::Surface(Surface::Back { image, .. } | Surface::Own { image, .. }) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotSurface));
        };
        Ok(image)
    }
}
