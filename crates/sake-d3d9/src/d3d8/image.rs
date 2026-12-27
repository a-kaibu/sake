//! 面とテクスチャの段の中身: 形 (D3DSURFACE_DESC・D3DVOLUME_DESC)、置き場所、Lock。
//!
//! 実機 (guest/d3d8lock.golden) の Lock は二つの作法に分かれる:
//! - テクスチャとその段の面: 矩形を確かめず、番地は左と上から計算するだけ。Lock している段の Lock は何も書かず、Unlock はいつも D3D_OK。
//!   DEFAULT でない置き場所はどの旗も受ける。
//! - 自分の中身を持つ面と立体の段: 面の外か空の矩形、Lock している面の Lock は行の幅と番地に 0 を書く。Lock していない面の Unlock は拒む。

use sake_save::Save;
use super::object::Level;
use super::texture::Layout;
use super::D3d8;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
pub(super) use sake_d3d9_core::d3d8::image::{Area, Copying, D16_LOCKABLE, Manner, POOL_DEFAULT, POOL_MANAGED, POOL_SCRATCH, POOL_SYSTEMMEM, Shape, USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET, packing};
use sake::win::state;

/// 画素の置き場所。
#[derive(Debug, Save)]
pub(super) enum Place {
    /// CPU が Lock できる: ゲストのメモリの先頭の番地。
    Guest(Va),
    /// CPU が Lock できない色の面: [`Shape::rows`] の行を詰めた画素。
    Host(Vec<u8>),
    /// CPU が Lock できない深度の面: 画素ごとの、深度 (上の 24 ビット) とステンシル (下の 8 ビット)。
    Depth(Vec<u32>),
}

/// 面かテクスチャの一つの段。
#[derive(Debug, Save)]
pub(super) struct Image {
    /// 形。
    pub(super) shape: Shape,
    /// 画素。
    pub(super) place: Place,
    /// Lock しているか。
    pub(super) locked: bool,
    /// 描画が読む、ゲストのメモリの画素の写し。書き換えた所のある間は `None`。
    pub(super) seen: Option<Vec<u8>>,
}

impl Image {
    /// 画素 `place` を持つ、Lock していない面。
    ///
    /// # 契約
    /// - 後: 形 `shape` と画素 `place` の面 @test(sake::guests d3d8init::the_default_host_matches_windows)
    pub(super) const fn new(shape: Shape, place: Place) -> Self {
        Image { shape, place, locked: false, seen: None }
    }

    /// CPU が Lock できない色の面 (画素は 0)。
    ///
    /// # 契約
    /// - 拒む: [`Shape::bytes`] の拒むもの
    /// - 後: 画素の全て 0 の面 @test(sake::guests d3d8init::the_default_host_matches_windows)
    pub(super) fn hosted(shape: Shape) -> Result<Self, End> {
        let len = shape.bytes().ok_or(state("面のバイト数"))?;
        Ok(Image::new(shape, Place::Host(vec![0; host_len(len)])))
    }

    /// CPU が Lock できない深度の面 (深度もステンシルも 0)。
    ///
    /// # 契約
    /// - 拒む: 画素の数が 32 ビットに収まらなければ `End`
    /// - 後: 画素の全て 0 の面 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn buried(shape: Shape) -> Result<Self, End> {
        let count = shape.pixels().ok_or(state("深度の面の画素の数"))?;
        Ok(Image::new(shape, Place::Depth(vec![0; host_len(count)])))
    }

    /// ゲストのメモリの先頭。
    ///
    /// # 契約
    /// - 拒む: CPU が Lock できない面なら `None`
    /// - 後: 先頭の番地 @test(sake::guests d3d8lock::the_default_host_matches_windows)
    pub(super) const fn base(&self) -> Option<Va> {
        match self.place {
            Place::Guest(base) => Some(base),
            Place::Host(_) | Place::Depth(_) => None,
        }
    }
}

/// Lock する段の指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    /// 面か立体の段のオブジェクト。
    Object(u32),
    /// テクスチャの段。
    Level(Level),
}

impl Spot {
    /// 指す段を持つテクスチャと段の番号。
    ///
    /// # 契約
    /// - 拒む: 自分の中身を持つ面なら `None`
    /// - 後: テクスチャと番号 @test(sake::guests d3d8lock::the_default_host_matches_windows)
    fn level(self, d3d: &D3d8) -> Option<Level> {
        match self {
            Spot::Object(this) => d3d.level(this),
            Spot::Level(level) => Some(level),
        }
    }

    /// 指す段と、Lock の作法。
    ///
    /// # 契約
    /// - 拒む: 段か面でない、または在る数を越える段なら `api` の `End`
    /// - 後: 段の中身。立体と自分の中身を持つ面は面の作法、他はテクスチャの作法 @test(sake::guests d3d8lock::the_default_host_matches_windows)
    pub(super) fn look<'a>(self, d3d: &'a D3d8, api: &'static str) -> Result<(&'a Image, Manner), End> {
        match (self.level(d3d), self) {
            (Some(level), _) => {
                let texture = d3d.texture(api, level.texture)?;
                let image = texture.images.get(level.index).ok_or(unsupported(api, D3d8Case::LevelIndex))?;
                Ok((image, if texture.layout == Layout::Volume { Manner::Boxed } else { Manner::Loose }))
            }
            (None, Spot::Object(this)) => Ok((d3d.image(api, this)?, Manner::Strict)),
            (None, Spot::Level(_)) => Err(state("テクスチャの段の指し方")),
        }
    }

    /// 指す段を変えるもの。
    ///
    /// # 契約
    /// - 拒む: 段か面でない、または在る数を越える段なら `api` の `End`
    /// - 後: 段の中身 @test(sake::guests d3d8lock::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &mut D3d8, &str) -> Result<&mut Image, End>)]
    pub(super) fn look_mut<'a>(self, d3d: &'a mut D3d8, api: &'static str) -> Result<&'a mut Image, End> {
        match (self.level(d3d), self) {
            (Some(level), _) => d3d.texture_mut(api, level.texture)?.images.get_mut(level.index).ok_or(unsupported(api, D3d8Case::LevelIndex)),
            (None, Spot::Object(this)) => d3d.image_mut(api, this),
            (None, Spot::Level(_)) => Err(state("テクスチャの段の指し方")),
        }
    }
}

/// 段 `spot` の、並びの詰まった画素。
///
/// # 契約
/// - 拒む: 段か面でないか、深度の面か、読めなければ `api` の `End`
/// - 後: [`Shape::bytes`] バイトの画素 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, Spot) -> Result<Vec<u8>, End>)]
pub(super) fn load(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, spot: Spot) -> Result<Vec<u8>, End> {
    let (image, _) = spot.look(ctx.dll(), api)?;
    let base = match image.place {
        Place::Host(ref pixels) => return Ok(pixels.clone()),
        Place::Guest(base) => base,
        Place::Depth(_) => return Err(unsupported(api, D3d8Case::CopyShape)),
    };
    let len = host_len(image.shape.bytes().ok_or(state("面のバイト数"))?);
    abi::read_vec(ctx.process(), ctx.env(), base, len).or_unsupported(api, D3d8Case::UnreadableArgs)
}

/// 段 `spot` の画素を `pixels` にする。
///
/// # 契約
/// - 前: `pixels` は [`Shape::bytes`] バイト @caller
/// - 拒む: 段か面でないか、深度の面か、書けなければ `api` の `End`
/// - 後: 画素は `pixels` @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, Spot, Vec<u8>) -> Result<(), End>)]
pub(super) fn store(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, spot: Spot, pixels: Vec<u8>) -> Result<(), End> {
    let image = spot.look_mut(ctx.dll_mut(), api)?;
    image.seen = None;
    let base = match image.place {
        Place::Host(ref mut kept) => {
            *kept = pixels;
            return Ok(());
        }
        Place::Guest(base) => base,
        Place::Depth(_) => return Err(unsupported(api, D3d8Case::CopyShape)),
    };
    abi::write_bytes(ctx.process(), ctx.env(), base, &pixels).or_unsupported(api, D3d8Case::UnwritableOut)
}

/// `words` を小さい方からのバイトの並びで `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ `api` の `End`
/// - 後: 書いた @test(sake::guests d3d8caps::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, &[u32]) -> Result<(), End>)]
pub(super) fn put_words(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, out: u32, words: &[u32]) -> Result<(), End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_unsupported(api, D3d8Case::UnwritableOut)
}

/// `from` から `N` 語を読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 読んだ語 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<[u32; N], End>)]
pub(super) fn get_words<const N: usize>(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, from: u32) -> Result<[u32; N], End> {
    abi::read_value(ctx.process(), ctx.env(), Va::new(from)).or_unsupported(api, D3d8Case::UnreadableArgs)
}
