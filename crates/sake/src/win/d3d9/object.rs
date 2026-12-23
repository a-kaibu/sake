//! Direct3D 9 のオブジェクトの種類と、番地から引くことと、参照の数。
//!
//! 実機 (guest/d3d9init.golden) の参照の数え方:
//! - 装置は作った IDirect3D9 の参照を一つ、資源・頂点の宣言・状態のブロックは装置の参照を一つずつ持つ。
//! - 裏の面と自動の深度の面は装置が持ち、見せる参照は 0 から始まる。0 から 1 になると装置の参照を一つ取り、0 に戻ると返す。
//! - テクスチャの段の面の参照は、テクスチャの参照そのもの。
//! - 装置に据えたテクスチャと頂点バッファと描く先は、参照が 0 になると装置の参照を返すが、外すまで残る (guest/d3d9state.golden・
//!   guest/d3d9view.golden)。状態のブロックの覚える資源も同じ (guest/d3d9block.golden)。
//!
//! どのオブジェクトも、見せる参照が 0 でない間だけ持ち主の参照を一つ持つ ([`retain`] と [`drop_reference`])。装置の持つ面・据えた資源・
//! ブロックの覚える資源は、参照の数に現れない留め ([`pin`]) で残る。参照も留めも無くなると消える。

use std::collections::BTreeMap;

use kome::Resource;

use super::D3d9;
use super::block::Block;
use super::code::Stage;
use super::declaration::Declaration;
use super::device::{Device, USAGE_RENDERTARGET};
use super::image::{Image, POOL_DEFAULT, Pixels};
use super::shader::Shader;
use super::state::release_values;
use super::texture::Texture;
use super::validator::Validator;
use super::vtables;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::d3d::Guid;
use crate::win::ole32::com::Interface;
use crate::win::state;

#[cfg(kani)]
mod proofs;

/// SetPrivateData で持たせたもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Private {
    /// バイトの写し。
    Bytes(Vec<u8>),
    /// 参照を一つ持つ Direct3D 9 のオブジェクト (D3DSPD_IUNKNOWN)。
    Object(u32),
}

/// 一つのオブジェクト。
#[derive(Debug)]
pub(super) struct Object {
    /// 見せる参照の数。
    refs: u32,
    /// 参照の数に現れない留めの数。
    pins: u32,
    /// 持たせたデータ。
    pub(super) private: BTreeMap<Guid, Private>,
    /// 優先の度合い (SetPriority)。
    pub(super) priority: u32,
    /// 種類と状態。
    kind: Kind,
}

/// 面の持ち主と中身。
#[derive(Debug)]
pub(super) enum Surface {
    /// テクスチャ `texture` の `level` 段 (中身はテクスチャが持つ)。
    Level {
        /// テクスチャのオブジェクト。
        texture: u32,
        /// 段の番号。
        level: usize,
    },
    /// 装置と共に作られて共に消える面 (裏の面と自動の深度の面)。
    Implicit {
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
pub(super) enum Class {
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
#[derive(Debug)]
pub(super) struct Buffer {
    /// 装置のオブジェクト。
    pub(super) device: u32,
    /// バイト数。
    pub(super) length: u32,
    /// 使い道 (D3DUSAGE_*)。
    pub(super) usage: u32,
    /// 頂点の形 (D3DFVF) かインデックスの形式 (D3DFORMAT)。
    pub(super) form: u32,
    /// 置き場所 (D3DPOOL)。
    pub(super) pool: u32,
    /// 中身の先頭。
    pub(super) base: Va,
}

/// オブジェクトの種類。
#[derive(Debug)]
pub(super) enum Kind {
    /// IDirect3D9。
    Factory,
    /// IDirect3DDevice9。
    Device(Box<Device>),
    /// IDirect3DSurface9。
    Surface(Surface),
    /// IDirect3DTexture9。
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
}

/// COM のインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ComKind {
    /// IDirect3D9。
    Factory,
    /// IDirect3DDevice9。
    Device,
    /// IDirect3DSurface9。
    Surface,
    /// IDirect3DTexture9。
    Texture,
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
}

impl ComKind {
    /// 関数の表。作る所は表を選ばない。
    ///
    /// # 契約
    /// - 後: インターフェイスの表 @test(sake::guests d3d9init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> &Interface)]
    pub(super) const fn interface(self) -> &'static Interface {
        match self {
            ComKind::Factory => &vtables::IDIRECT3D9,
            ComKind::Device => &vtables::IDIRECT3DDEVICE9,
            ComKind::Surface => &vtables::IDIRECT3DSURFACE9,
            ComKind::Texture => &vtables::IDIRECT3DTEXTURE9,
            ComKind::VertexBuffer => &vtables::IDIRECT3DVERTEXBUFFER9,
            ComKind::IndexBuffer => &vtables::IDIRECT3DINDEXBUFFER9,
            ComKind::Declaration => &vtables::IDIRECT3DVERTEXDECLARATION9,
            ComKind::VertexShader => &vtables::IDIRECT3DVERTEXSHADER9,
            ComKind::PixelShader => &vtables::IDIRECT3DPIXELSHADER9,
            ComKind::Validator => &vtables::IDIRECT3DSHADERVALIDATOR9,
            ComKind::StateBlock => &vtables::IDIRECT3DSTATEBLOCK9,
        }
    }
}

impl Kind {
    /// この種類のオブジェクトのインターフェイス。
    ///
    /// # 契約
    /// - 後: 種類がただ一つに決めるインターフェイス @kani(d3d9_kind_interfaces) @test(sake::guests d3d9init::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> ComKind)]
    pub(super) const fn com_kind(&self) -> ComKind {
        match self {
            Kind::Factory => ComKind::Factory,
            Kind::Device(_) => ComKind::Device,
            Kind::Surface(_) => ComKind::Surface,
            Kind::Texture(_) => ComKind::Texture,
            Kind::VertexBuffer(_) => ComKind::VertexBuffer,
            Kind::IndexBuffer(_) => ComKind::IndexBuffer,
            Kind::Declaration(_) => ComKind::Declaration,
            Kind::Shader(shader) => match shader.stage {
                Stage::Vertex => ComKind::VertexShader,
                Stage::Pixel => ComKind::PixelShader,
            },
            Kind::Validator(_) => ComKind::Validator,
            Kind::StateBlock(_) => ComKind::StateBlock,
        }
    }

    /// 見せる参照が 0 でない間、参照を一つ持つ相手。
    ///
    /// # 契約
    /// - 拒む: 相手が無ければ `None`
    /// - 後: 装置なら作った IDirect3D9、他は装置。テクスチャの段の面の参照はテクスチャの参照なので `None`
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
    const fn owner(&self) -> Option<u32> {
        match self {
            Kind::Factory | Kind::Validator(_) | Kind::Surface(Surface::Level { .. }) => None,
            Kind::Device(device) => Some(device.factory),
            Kind::Texture(texture) => Some(texture.device),
            Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => Some(buffer.device),
            Kind::Surface(Surface::Implicit { device, .. } | Surface::Own { device, .. }) => Some(*device),
            Kind::Declaration(declaration) => Some(declaration.device),
            Kind::StateBlock(block) => Some(block.device),
            Kind::Shader(shader) => Some(shader.device),
        }
    }
}

impl Object {
    /// 参照を一つ増やし、増やした後の数を返す。
    ///
    /// # 契約
    /// - 拒む: 数があふれれば `None`
    /// - 後: 一つ増えた数 @kani(d3d9_reference_counts)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 増やした後の数は 0 でないどの値もありうる
    #[flux_rs::spec(fn(&mut Self) -> Option<u32>)]
    fn raise(&mut self) -> Option<u32> {
        self.refs = self.refs.checked_add(1)?;
        Some(self.refs)
    }

    /// 参照を一つ減らし、次にすることを返す。
    ///
    /// # 契約
    /// - 後: 段の面は何も変えず、他は参照を一つ減らす (0 は 0 のまま) @kani(d3d9_reference_counts)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self) -> Lowered)]
    const fn lower(&mut self) -> Lowered {
        if let Kind::Surface(Surface::Level { texture, .. }) = &self.kind {
            return Lowered::Shared { texture: *texture };
        }
        self.refs = self.refs.saturating_sub(1);
        match (self.refs, self.pins) {
            (0, 0) => Lowered::Gone,
            (0, _) => Lowered::Hidden,
            (refs, _) => Lowered::Left(refs),
        }
    }
}

impl D3d9 {
    /// 装置 `device` の DEFAULT の資源のバイト数の和。
    ///
    /// # 契約
    /// - 拒む: 面のバイト数が 32 ビットに収まらなければ `End`
    /// - 後: 装置の面・テクスチャの段・頂点とインデックスのバッファのうち、置き場所が DEFAULT のもののバイト数の和 @test(sake::guests d3d9view::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Result<u64, End>)]
    pub(super) fn video_bytes(&self, device: u32) -> Result<u64, End> {
        let mut total = 0u64;
        for object in self.objects.values() {
            if object.kind.owner() != Some(device) {
                continue;
            }
            let images = match &object.kind {
                Kind::Surface(Surface::Implicit { image, .. } | Surface::Own { image, .. }) => std::slice::from_ref(image).iter().collect(),
                Kind::Texture(texture) => texture.images(),
                Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => {
                    if buffer.pool == POOL_DEFAULT {
                        total = total.saturating_add(u64::from(buffer.length));
                    }
                    Vec::new()
                }
                Kind::Factory | Kind::Device(_) | Kind::Surface(Surface::Level { .. }) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) => Vec::new(),
            };
            for image in images {
                if image.shape.pool == POOL_DEFAULT {
                    total = total.saturating_add(u64::from(image.shape.bytes()?));
                }
            }
        }
        Ok(total)
    }

    /// 面 `surface` の中身を持つオブジェクト。
    ///
    /// # 契約
    /// - 後: テクスチャの段の面ならテクスチャ、他は `surface` 自身 @test(sake::guests d3d9view::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    pub(super) fn keeper(&self, surface: u32) -> u32 {
        match self.objects.get(&surface) {
            Some(Object { kind: Kind::Surface(Surface::Level { texture, .. }), .. }) => *texture,
            Some(_) | None => surface,
        }
    }

    /// 作った区画 `addr` を、見せる参照 `refs` のオブジェクトとして覚える。
    ///
    /// # 契約
    /// - 前: `addr` は作ったばかりの区画 @caller
    /// - 後: `addr` のオブジェクトは参照 `refs` の `kind`
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地と数はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Kind))]
    pub(super) fn adopt(&mut self, addr: u32, refs: u32, kind: Kind) {
        self.objects.insert(addr, Object { refs, pins: 0, private: BTreeMap::new(), priority: 0, kind });
    }

    /// 番地 `this` のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: Direct3D 9 のオブジェクトでなければ `End`
    /// - 後: そのオブジェクト
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Object, End>)]
    pub(super) fn object(&self, api: &'static str, this: u32) -> Result<&Object, End> {
        self.objects.get(&this).ok_or(unsupported(api, D3d9Case::NotDirect3dObject))
    }

    /// [`D3d9::object`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: Direct3D 9 のオブジェクトでなければ `End`
    /// - 後: そのオブジェクト (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Object, End>)]
    pub(super) fn object_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Object, End> {
        self.objects.get_mut(&this).ok_or(unsupported(api, D3d9Case::NotDirect3dObject))
    }

    /// 番地 `this` のオブジェクトの種類と状態。
    ///
    /// # 契約
    /// - 拒む: Direct3D 9 のオブジェクトでなければ `End`
    /// - 後: そのオブジェクトの状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Kind, End>)]
    pub(super) fn kind(&self, api: &'static str, this: u32) -> Result<&Kind, End> {
        Ok(&self.object(api, this)?.kind)
    }

    /// [`D3d9::kind`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: Direct3D 9 のオブジェクトでなければ `End`
    /// - 後: そのオブジェクトの状態 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Kind, End>)]
    fn kind_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Kind, End> {
        Ok(&mut self.object_mut(api, this)?.kind)
    }

    /// `this` が IDirect3D9 であることを確かめる。
    ///
    /// # 契約
    /// - 拒む: IDirect3D9 でなければ `End`
    /// - 後: IDirect3D9 のオブジェクト
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<(), End>)]
    pub(super) fn factory(&self, api: &'static str, this: u32) -> Result<(), End> {
        if matches!(self.kind(api, this)?, Kind::Factory) { Ok(()) } else { Err(unsupported(api, D3d9Case::NotFactory)) }
    }

    /// 装置 `this` の状態。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice9 でなければ `End`
    /// - 後: 装置の状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Device, End>)]
    pub(super) fn device(&self, api: &'static str, this: u32) -> Result<&Device, End> {
        let Kind::Device(device) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotDevice));
        };
        Ok(device)
    }

    /// [`D3d9::device`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice9 でなければ `End`
    /// - 後: 装置の状態 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Device, End>)]
    pub(super) fn device_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Device, End> {
        let Kind::Device(device) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotDevice));
        };
        Ok(device)
    }

    /// テクスチャ `this` の状態。
    ///
    /// # 契約
    /// - 拒む: IDirect3DTexture9 でなければ `End`
    /// - 後: テクスチャの状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Texture, End>)]
    pub(super) fn texture(&self, api: &'static str, this: u32) -> Result<&Texture, End> {
        let Kind::Texture(texture) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotTexture));
        };
        Ok(texture)
    }

    /// [`D3d9::texture`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: IDirect3DTexture9 でなければ `End`
    /// - 後: テクスチャの状態 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Texture, End>)]
    pub(super) fn texture_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Texture, End> {
        let Kind::Texture(texture) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotTexture));
        };
        Ok(texture)
    }

    /// 頂点バッファ `this` の状態。
    ///
    /// # 契約
    /// - 拒む: IDirect3DVertexBuffer9 でなければ `End`
    /// - 後: 頂点バッファの状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Buffer, End>)]
    pub(super) fn vertex_buffer(&self, api: &'static str, this: u32) -> Result<&Buffer, End> {
        let Kind::VertexBuffer(buffer) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotVertexBuffer));
        };
        Ok(buffer)
    }

    /// インデックスのバッファ `this` の状態。
    ///
    /// # 契約
    /// - 拒む: IDirect3DIndexBuffer9 でなければ `End`
    /// - 後: インデックスのバッファの状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Buffer, End>)]
    pub(super) fn index_buffer(&self, api: &'static str, this: u32) -> Result<&Buffer, End> {
        let Kind::IndexBuffer(buffer) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotIndexBuffer));
        };
        Ok(buffer)
    }

    /// 頂点かインデックスのバッファ `this` の種類と状態 (Lock は二つで同じ)。
    ///
    /// # 契約
    /// - 拒む: IDirect3DVertexBuffer9 でも IDirect3DIndexBuffer9 でもなければ `End`
    /// - 後: バッファのインターフェイスと状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<(ComKind, &Buffer), End>)]
    pub(super) fn buffer(&self, api: &'static str, this: u32) -> Result<(ComKind, &Buffer), End> {
        let kind = self.kind(api, this)?;
        let (Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer)) = kind else {
            return Err(unsupported(api, D3d9Case::NotBuffer));
        };
        Ok((kind.com_kind(), buffer))
    }

    /// 状態のブロック `this`。
    ///
    /// # 契約
    /// - 拒む: IDirect3DStateBlock9 でなければ `End`
    /// - 後: ブロックの状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Block, End>)]
    pub(super) fn block(&self, api: &'static str, this: u32) -> Result<&Block, End> {
        let Kind::StateBlock(block) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotStateBlock));
        };
        Ok(block)
    }

    /// [`D3d9::block`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: IDirect3DStateBlock9 でなければ `End`
    /// - 後: ブロックの状態 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Block, End>)]
    pub(super) fn block_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Block, End> {
        let Kind::StateBlock(block) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotStateBlock));
        };
        Ok(block)
    }

    /// 頂点の宣言 `this`。
    ///
    /// # 契約
    /// - 拒む: IDirect3DVertexDeclaration9 でなければ `End`
    /// - 後: 宣言の状態
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Declaration, End>)]
    pub(super) fn declaration(&self, api: &'static str, this: u32) -> Result<&Declaration, End> {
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
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<u32, End>)]
    pub(super) fn maker(&self, api: &'static str, this: u32) -> Result<u32, End> {
        match self.kind(api, self.keeper(this))? {
            Kind::Device(_) => Err(unsupported(api, D3d9Case::NotDirect3dObject)),
            kind @ (Kind::Factory | Kind::Surface(_) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_)) => kind.owner().ok_or(unsupported(api, D3d9Case::NotDirect3dObject)),
        }
    }

    /// 頂点かピクセルのシェーダー `this`。
    ///
    /// # 契約
    /// - 拒む: IDirect3DVertexShader9 でも IDirect3DPixelShader9 でもなければ `End`
    /// - 後: 作ったシェーダー
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Shader, End>)]
    pub(super) fn shader(&self, api: &'static str, this: u32) -> Result<&Shader, End> {
        let Kind::Shader(shader) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotShader));
        };
        Ok(shader)
    }

    /// 検査 `this` の書き換えられる状態。
    ///
    /// # 契約
    /// - 拒む: IDirect3DShaderValidator9 でなければ `End`
    /// - 後: 検査の状態 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Validator, End>)]
    pub(super) fn validator_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Validator, End> {
        let Kind::Validator(validator) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotValidator));
        };
        Ok(validator)
    }

    /// 面 `this` が一番大きい段の面なら、そのテクスチャ。
    ///
    /// # 契約
    /// - 拒む: IDirect3DSurface9 でなければ `End`
    /// - 後: テクスチャの 0 番の段の面なら `Some(テクスチャ)`、他の面なら `None` @test(sake::guests d3d9tex::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<Option<u32>, End>)]
    pub(super) fn largest_level(&self, api: &'static str, this: u32) -> Result<Option<u32>, End> {
        match self.kind(api, this)? {
            Kind::Surface(Surface::Level { texture, level: 0 }) => Ok(Some(*texture)),
            Kind::Surface(Surface::Level { .. } | Surface::Implicit { .. } | Surface::Own { .. }) => Ok(None),
            Kind::Factory | Kind::Device(_) | Kind::Texture(_) | Kind::VertexBuffer(_) | Kind::IndexBuffer(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) => Err(unsupported(api, D3d9Case::NotSurface)),
        }
    }

    /// 面 `this` の中身。テクスチャの段の面はテクスチャの段の中身。
    ///
    /// # 契約
    /// - 拒む: IDirect3DSurface9 でなければ `End`
    /// - 後: 面の形と画素
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<&Image, End>)]
    pub(super) fn image(&self, api: &'static str, this: u32) -> Result<&Image, End> {
        let Kind::Surface(surface) = self.kind(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotSurface));
        };
        match surface {
            Surface::Implicit { image, .. } | Surface::Own { image, .. } => Ok(image),
            Surface::Level { texture, level } => self.texture(api, *texture)?.image(*level).ok_or(state("面の指すテクスチャの段が無い")),
        }
    }

    /// 面 `this` の、写す・塗る方法の規則が見る種類。
    ///
    /// # 契約
    /// - 拒む: IDirect3DSurface9 でなければ `End`
    /// - 後: 画素の置き場所・使い道・持ち主から決まる種類 @test(sake::guests d3d9copy::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<Class, End>)]
    pub(super) fn class(&self, api: &'static str, this: u32) -> Result<Class, End> {
        let image = self.image(api, this)?;
        Ok(if matches!(image.pixels, Pixels::Depth) {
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
    ///
    /// # 契約
    /// - 拒む: IDirect3DSurface9 でなければ `End`
    /// - 後: 面の形と画素 (自らは変えない)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Image, End>)]
    pub(super) fn image_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Image, End> {
        if let Kind::Surface(Surface::Level { texture, level }) = self.kind(api, this)? {
            let (texture, level) = (*texture, *level);
            return self.texture_mut(api, texture)?.image_mut(level).ok_or(state("面の指すテクスチャの段が無い"));
        }
        let Kind::Surface(Surface::Implicit { image, .. } | Surface::Own { image, .. }) = self.kind_mut(api, this)? else {
            return Err(unsupported(api, D3d9Case::NotSurface));
        };
        Ok(image)
    }
}

/// `kind` の新しいオブジェクトを、見せる参照 `refs` で作る。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: [`Kind::interface`] の区画を作り、参照 `refs` の `kind` のオブジェクトとして覚えて、その番地
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる。オブジェクトは覚えない
/// - 順序: 区画を作ってからオブジェクトを覚える
///
/// 篩型で絞らない: 参照の数はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, Kind) -> Result<u32, End>)]
pub(super) fn new_object(ctx: &mut Ctx<'_, '_, D3d9>, refs: u32, kind: Kind) -> Result<u32, End> {
    let addr = ctx.com_object(kind.com_kind().interface())?;
    ctx.dll_mut().adopt(addr, refs, kind);
    Ok(addr)
}

/// 装置 `device` のものとして参照 1 のオブジェクトを作り、装置の参照を一つ取る。
///
/// # 契約
/// - 拒む: COM の区画を作れないか、装置の参照があふれれば `End`
/// - 後: 新しいオブジェクトの番地。装置の参照は一つ増える @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置の参照を増やした後で区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Kind) -> Result<u32, End>)]
pub(super) fn new_child(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, kind: Kind) -> Result<u32, End> {
    retain(ctx.dll_mut(), api, device)?;
    new_object(ctx, 1, kind)
}

/// 装置 `device` のものとして参照 1 のオブジェクトを作り、番地を `out` に書いて D3D_OK を返す。
///
/// # 契約
/// - 拒む: [`new_child`] の拒むものか、書けない出力先なら `End`
/// - 後: `out` に新しいオブジェクトの番地。装置の参照は一つ増える @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Kind, u32) -> Result<Reply, End>)]
pub(super) fn give_child(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, device: u32, kind: Kind, out: u32) -> Result<Reply, End> {
    let made = new_child(ctx, api, device, kind)?;
    super::image::put_words(ctx, api, out, &[made])?;
    Ok(Reply::Return(super::D3D_OK))
}

/// `this` の参照を一つ増やし、増やした後の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 段の面ならテクスチャの、他はそのオブジェクトの参照が一つ増えた数。0 から 1 になれば持ち主の参照も増える @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 変えうる d3d — 持ち主の参照を増やした後で面の参照があふれる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<u32, End>)]
pub(super) fn retain(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<u32, End> {
    let object = d3d.object(api, this)?;
    if let Kind::Surface(Surface::Level { texture, .. }) = &object.kind {
        let texture = *texture;
        return retain(d3d, api, texture);
    }
    if let (0, Some(owner)) = (object.refs, object.kind.owner()) {
        raise(d3d, api, owner)?;
    }
    raise(d3d, api, this)
}

/// 在るオブジェクト `object` の参照を増やして `out` に書く。
///
/// # 契約
/// - 拒む: オブジェクトでないか、書けない出力先なら `End`
/// - 後: `out` は `object` で、参照が一つ増えて D3D_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<Reply, End>)]
pub(super) fn give(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, object: u32, out: u32) -> Result<Reply, End> {
    retain(ctx.dll_mut(), api, object)?;
    super::image::put_words(ctx, api, out, &[object])?;
    Ok(Reply::Return(super::D3D_OK))
}

/// オブジェクト `this` の数だけを一つ増やす。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。あふれれば `Limit(Objects)`
/// - 後: 増やした後の数
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<u32, End>)]
fn raise(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<u32, End> {
    d3d.object_mut(api, this)?.raise().ok_or(End::Limit(Resource::Objects))
}

/// 参照を一つ減らした後のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lowered {
    /// 残る参照の数 (0 でない)。
    Left(u32),
    /// テクスチャの段の面。数えるのはテクスチャの参照。
    Shared {
        /// 面を持つテクスチャ。
        texture: u32,
    },
    /// 参照は無くなったが、留めが残る。
    Hidden,
    /// 参照も留めも無くなった。
    Gone,
}

/// `this` の参照を一つ手放し、手放した後の数を返す。0 になれば持ち主の参照を返し、留めが無ければオブジェクトを消す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでないか、DC を取ったままの面が消えるなら `End`
/// - 後: 段の面ならテクスチャの、他はそのオブジェクトの参照が一つ減った数。0 になれば持ち主の参照を返し、留めてあれば残し、他は中身と区画を返す @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で領域か区画を返す途中で止まる
/// - 順序: オブジェクトを消してから持ち主の参照を返す
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<u32, End>)]
pub(super) fn drop_reference(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<u32, End> {
    let object = ctx.dll_mut().object_mut(api, this)?;
    let owner = object.kind.owner();
    let gone = match object.lower() {
        Lowered::Left(refs) => return Ok(refs),
        Lowered::Shared { texture } => return drop_reference(ctx, api, texture),
        Lowered::Hidden => false,
        Lowered::Gone => true,
    };
    if gone {
        destroy(ctx, api, this)?;
    }
    if let Some(owner) = owner {
        drop_reference(ctx, api, owner)?;
    }
    Ok(0)
}

/// オブジェクト `this` を参照の数に現れずに留める。テクスチャの段の面はテクスチャを留める。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。あふれれば `Limit(Objects)`
/// - 後: 留めが一つ増えた @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<(), End>)]
pub(super) fn pin(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<(), End> {
    let kept = d3d.keeper(this);
    let object = d3d.object_mut(api, kept)?;
    object.pins = object.pins.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    Ok(())
}

/// オブジェクト `this` の留めを一つ外し、参照も留めも無くなれば消す。
///
/// # 契約
/// - 前: `this` は [`pin`] で留めたオブジェクト @caller
/// - 拒む: 留めが無いか、消せなければ `End`
/// - 後: 留めが一つ減り、参照も留めも無ければ中身と区画が無い @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で領域か区画を返す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<(), End>)]
pub(super) fn unpin(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<(), End> {
    let kept = ctx.dll().keeper(this);
    let object = ctx.dll_mut().object_mut(api, kept)?;
    object.pins = object.pins.checked_sub(1).ok_or(state("留めていない Direct3D 9 のオブジェクト"))?;
    if (object.refs, object.pins) == (0, 0) { destroy(ctx, api, kept) } else { Ok(()) }
}

/// オブジェクト `this` を外し、中身の領域と区画を返す。
///
/// # 契約
/// - 前: `this` は参照も留めも無くなったオブジェクト @caller
/// - 拒む: オブジェクトが無いか、DC を取ったままの面か、領域か区画を返せなければ `End`
/// - 後: オブジェクトとテクスチャの段の面と、それらの中身が無い。装置と状態のブロックの留めと、持たせたオブジェクトの参照を返した
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で領域か区画を返す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<(), End>)]
fn destroy(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32) -> Result<(), End> {
    let object = ctx.dll_mut().objects.remove(&this).ok_or(state("消す Direct3D 9 のオブジェクトが無い"))?;
    let (mut memory, mut held) = (None, false);
    match object.kind {
        Kind::Factory | Kind::Validator(_) | Kind::Surface(Surface::Level { .. }) | Kind::Declaration(_) | Kind::Shader(_) => {}
        Kind::Device(device) => {
            for kept in device.pinned() {
                unpin(ctx, api, kept)?;
            }
        }
        Kind::StateBlock(block) => release_values(ctx, api, block.values)?,
        Kind::Surface(Surface::Implicit { image, .. } | Surface::Own { image, .. }) => (memory, held) = (image.memory(), image.drawn_on()),
        Kind::Texture(texture) => {
            (memory, held) = (texture.memory, texture.drawn_on());
            for level in texture.surfaces() {
                destroy(ctx, api, level)?;
            }
        }
        Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => memory = Some(buffer.base),
    }
    if held {
        return Err(unsupported(api, D3d9Case::DcOutlivesSurface));
    }
    if let Some(base) = memory {
        ctx.free_surface_memory(base)?;
    }
    for given in object.private.into_values() {
        release_private(ctx, api, given)?;
    }
    ctx.free_com_object(this)
}

/// 持たせたデータ `given` を手放す。
///
/// # 契約
/// - 前: `given` はもうどのオブジェクトも持たない @caller
/// - 拒む: オブジェクトを消せなければ `End`
/// - 後: オブジェクトなら、その参照が一つ減った @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを消す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Private) -> Result<(), End>)]
pub(super) fn release_private(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, given: Private) -> Result<(), End> {
    match given {
        Private::Bytes(_) => Ok(()),
        Private::Object(object) => drop_reference(ctx, api, object).map(|_| ()),
    }
}

/// どのインターフェイスでも同じ AddRef — 増やした後の参照の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照を一つ増やした後の数 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置の参照を増やした後で面の参照があふれる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(retain(ctx.dll_mut(), "IUnknown::AddRef", this)?))
}

/// どのインターフェイスでも同じ Release — 手放した後の参照の数を返す。
///
/// # 契約
/// - 拒む: Direct3D 9 のオブジェクトでなければ `End`
/// - 後: 参照を一つ減らした後の数。0 ならオブジェクトは無い (装置の持つ面は残る) @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(drop_reference(ctx, "IUnknown::Release", this)?))
}
