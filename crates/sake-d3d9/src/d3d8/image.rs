//! 面とテクスチャの段の中身: 形 (D3DSURFACE_DESC・D3DVOLUME_DESC)、置き場所、Lock。
//!
//! 実機 (guest/d3d8lock.golden) の Lock は二つの作法に分かれる:
//! - テクスチャとその段の面: 矩形を確かめず、番地は左と上から計算するだけ。Lock している段の Lock は何も書かず、Unlock はいつも D3D_OK。
//!   DEFAULT でない置き場所はどの旗も受ける。
//! - 自分の中身を持つ面と立体の段: 面の外か空の矩形、Lock している面の Lock は行の幅と番地に 0 を書く。Lock していない面の Unlock は拒む。

use sake_save::Save;
use super::object::{Kind, Level};
use super::texture::Layout;
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_raster::geom::Rect;
pub(super) use sake_d3d9_core::d3d8::image::{Area, Copying, D16_LOCKABLE, Manner, POOL_DEFAULT, POOL_MANAGED, POOL_SCRATCH, POOL_SYSTEMMEM, Shape, Span, USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET, packing, takes_flags};
use sake_d3d9_core::d3d8::image::{LockFlags, Placed, LOCK_NO_DIRTY_UPDATE, LOCK_READONLY};
use sake::win::state;

/// 画素の置き場所。
#[derive(Debug, Save)]
pub(super) enum Place {
    /// CPU が Lock できる: ゲストのメモリの先頭の番地。
    #[save(1)]
    Guest(#[save(1)] Va),
    /// CPU が Lock できない色の面: [`Shape::rows`] の行を詰めた画素。
    #[save(2)]
    Host(#[save(1)] Vec<u8>),
    /// CPU が Lock できない深度の面: 画素ごとの、深度 (上の 24 ビット) とステンシル (下の 8 ビット)。
    #[save(3)]
    Depth(#[save(1)] Vec<u32>),
}

/// 面かテクスチャの一つの段。
#[derive(Debug, Save)]
pub(super) struct Image {
    /// 形。
    #[save(1)]
    pub(super) shape: Shape,
    /// 画素。
    #[save(2)]
    pub(super) place: Place,
    /// Lock しているか。
    #[save(3)]
    pub(super) locked: bool,
    /// 描画が読む、ゲストのメモリの画素の写し。書き換えた所のある間は `None`。
    #[save(4)]
    pub(super) seen: Option<Vec<u8>>,
}

impl Image {
    /// 画素 `place` を持つ、Lock していない面。
    ///
    /// # 契約
    /// - 後: 形 `shape` と画素 `place` の面 @test(sake::guests d3d8init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (覚えるだけ)
    pub(super) const fn new(shape: Shape, place: Place) -> Self {
        Image { shape, place, locked: false, seen: None }
    }

    /// CPU が Lock できない色の面 (画素は 0)。
    ///
    /// # 契約
    /// - 拒む: [`Shape::bytes`] の拒むもの
    /// - 後: 画素の全て 0 の面 @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    pub(super) fn hosted(shape: Shape) -> Result<Self, End> {
        let len = shape.bytes().ok_or(state("面のバイト数"))?;
        Ok(Image::new(shape, Place::Host(vec![0; host_len(len)])))
    }

    /// CPU が Lock できない深度の面 (深度もステンシルも 0)。
    ///
    /// # 契約
    /// - 拒む: 画素の数が 32 ビットに収まらなければ `End`
    /// - 後: 画素の全て 0 の面 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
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
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
    /// - 変える: d3d
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Self, &mut D3d8, &str) -> Result<&mut Image, End>)]
    pub(super) fn look_mut<'a>(self, d3d: &'a mut D3d8, api: &'static str) -> Result<&'a mut Image, End> {
        match (self.level(d3d), self) {
            (Some(level), _) => d3d.texture_mut(api, level.texture)?.images.get_mut(level.index).ok_or(unsupported(api, D3d8Case::LevelIndex)),
            (None, Spot::Object(this)) => d3d.image_mut(api, this),
            (None, Spot::Level(_)) => Err(state("テクスチャの段の指し方")),
        }
    }
}

/// Lock の頼み。
#[derive(Clone, Copy, Debug)]
pub(super) struct Lock {
    /// Lock する段。
    pub(super) spot: Spot,
    /// D3DLOCKED_RECT か D3DLOCKED_BOX の番地。
    pub(super) out: u32,
    /// RECT か D3DBOX の番地。全体なら 0。
    pub(super) part: u32,
    /// D3DLOCK_*。
    pub(super) flags: u32,
}

/// 段 `lock.spot` を Lock する。立体なら行と一枚の幅と番地、面なら行の幅と番地を書く。
///
/// # 契約
/// - 拒む: 段か面でない、在る数を越える段、読めない矩形、書けない出力先なら `End`
/// - 後: Lock して D3D_OK。拒む頼みは INVALIDCALL で、Lock しているテクスチャの段だけは何も書かず、他は 0 を書く。DEFAULT でないテクスチャの初めの段の書く Lock は矩形を書き換えた所に足す @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, Lock) -> Result<u32, End>)]
pub(super) fn lock_spot(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, lock: Lock) -> Result<u32, End> {
    let Lock { spot, out, part, flags } = lock;
    let (image, manner) = spot.look(ctx.dll(), api)?;
    if (image.locked, manner) == (true, Manner::Loose) {
        return Ok(INVALIDCALL);
    }
    let (shape, base, locked) = (image.shape, image.base(), image.locked);
    let volume = manner == Manner::Boxed;
    let span = read_span(ctx, api, part, shape, volume)?;
    let words = |pitch: u32, slice: u32, bits: u32| if volume { vec![pitch, slice, bits] } else { vec![pitch, bits] };
    let Some(base) = base.filter(|_| !locked && takes_flags(manner, shape.pool, LockFlags(flags)) && (manner == Manner::Loose || part == 0 || span.fits(shape))) else {
        put_words(ctx, api, out, &words(0, 0, 0))?;
        return Ok(INVALIDCALL);
    };
    let Placed { pitch, slice, bits } = span.placed(shape, base.get()).ok_or(state("Lock の番地"))?;
    put_words(ctx, api, out, &words(pitch, slice, bits))?;
    let image = spot.look_mut(ctx.dll_mut(), api)?;
    image.locked = true;
    let writes = flags & (LOCK_READONLY | LOCK_NO_DIRTY_UPDATE) == 0;
    if writes {
        image.seen = None;
    }
    if let (Some(level), true) = (spot.level(ctx.dll()), writes) {
        ctx.dll_mut().texture_mut(api, level.texture)?.touch(level.index, &span);
    }
    Ok(D3D_OK)
}

/// `part` の RECT か D3DBOX (`volume`) の範囲。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 読んだ範囲。`part` が 0 なら形 `shape` の全て @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Shape, bool) -> Result<Span, End>)]
pub(super) fn read_span(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, part: u32, shape: Shape, volume: bool) -> Result<Span, End> {
    let end = |size: u32| i32::try_from(size).or(Err(state("面の大きさ")));
    if part == 0 {
        return Ok(Span { rect: Rect { left: 0, top: 0, right: end(shape.width)?, bottom: end(shape.height)? }, front: 0, back: end(shape.depth)? });
    }
    if !volume {
        let rect = abi::read_value(ctx.process(), ctx.env(), Va::new(part)).or_unsupported(api, D3d8Case::UnreadableArgs)?;
        return Ok(Span { rect, front: 0, back: 1 });
    }
    let [left, top, right, bottom, front, back] = get_words(ctx, api, part)?.map(u32::cast_signed);
    Ok(Span { rect: Rect { left, top, right, bottom }, front, back })
}

/// 段 `spot` の Lock を解く。
///
/// # 契約
/// - 拒む: 段か面でないか、在る数を越える段なら `api` の `End`
/// - 後: Lock していない。Lock できないテクスチャの段と、面の作法で Lock していない段は INVALIDCALL、他は D3D_OK @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d8, &str, Spot) -> Result<u32, End>)]
pub(super) fn unlock_spot(d3d: &mut D3d8, api: &'static str, spot: Spot) -> Result<u32, End> {
    let (image, manner) = spot.look(d3d, api)?;
    let answer = if image.base().is_none() || (!image.locked && manner != Manner::Loose) { INVALIDCALL } else { D3D_OK };
    spot.look_mut(d3d, api)?.locked = false;
    Ok(answer)
}

/// 段 `spot` の、並びの詰まった画素。
///
/// # 契約
/// - 拒む: 段か面でないか、深度の面か、読めなければ `api` の `End`
/// - 後: [`Shape::bytes`] バイトの画素 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 画素はどの値でも (写すだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32) -> Result<[u32; N], End>)]
pub(super) fn get_words<const N: usize>(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, from: u32) -> Result<[u32; N], End> {
    abi::read_value(ctx.process(), ctx.env(), Va::new(from)).or_unsupported(api, D3d8Case::UnreadableArgs)
}

/// 種類 `kind` の面の、見せるバイト数。
///
/// # 契約
/// - 拒む: [`Shape::bytes`] の拒むもの
/// - 後: テクスチャの段と、使い道の無い面は画素のバイト数、描く先と深度の面は 0 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (形を並べるだけ)
pub(super) fn shown_size(kind: &Kind, shape: Shape) -> Result<u32, End> {
    match (kind, shape.usage) {
        (Kind::Surface(_), USAGE_RENDERTARGET | USAGE_DEPTHSTENCIL) => Ok(0),
        _ => shape.bytes().ok_or(state("面のバイト数")),
    }
}
