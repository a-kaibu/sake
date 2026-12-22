//! 面とテクスチャの段の中身: 形 (D3DSURFACE_DESC)、置き場所、Lock。

use super::bits::{X8R8G8B8, lockable};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::abi::{self, Guest};
use crate::win::geom::Rect;
use crate::win::state;

/// D3DPOOL_DEFAULT。
pub(super) const POOL_DEFAULT: u32 = 0;
/// D3DPOOL_MANAGED。
pub(super) const POOL_MANAGED: u32 = 1;
/// D3DPOOL_SYSTEMMEM。
pub(super) const POOL_SYSTEMMEM: u32 = 2;

/// 1 画素が 4 バイトの形式 (測った形式はどれも行の幅が画素の数の 4 倍) の 1 画素のバイト数。
const PIXEL: u32 = 4;

/// D3DLOCK_READONLY。
const LOCK_READONLY: u32 = 0x10;
/// D3DLOCK_NOSYSLOCK。
const LOCK_NOSYSLOCK: u32 = 0x800;
/// D3DLOCK_DISCARD。
const LOCK_DISCARD: u32 = 0x2000;
/// D3DLOCK_NO_DIRTY_UPDATE。
const LOCK_NO_DIRTY_UPDATE: u32 = 0x8000;

/// 画素の置き場所。
#[derive(Debug)]
pub(super) enum Pixels {
    /// CPU が Lock できる: ゲストのメモリの先頭の番地。
    Guest(Va),
    /// CPU が Lock できない色の面: 行の詰まった 4 バイトずつの画素。
    Host(Vec<u8>),
    /// CPU が Lock できない深度の面 (値を読む方法は無い)。
    Depth,
}

impl Pixels {
    /// ホストに置いた色の画素。
    ///
    /// # 契約
    /// - 拒む: ホストに置いた色の面でなければ `None`
    /// - 後: 行の詰まった画素 @test(sake::guests d3d9init::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 画素の数は面の形で決まる
    #[flux_rs::spec(fn(&mut Self) -> Option<&mut Vec<u8>>)]
    pub(super) const fn host_mut(&mut self) -> Option<&mut Vec<u8>> {
        match self {
            Pixels::Host(pixels) => Some(pixels),
            Pixels::Guest(_) | Pixels::Depth => None,
        }
    }
}

/// 面の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    /// 形式 (D3DFORMAT)。
    pub(super) format: u32,
    /// 使い道 (D3DUSAGE_*)。
    pub(super) usage: u32,
    /// 置き場所 (D3DPOOL)。
    pub(super) pool: u32,
    /// 幅。
    pub(super) width: u32,
    /// 高さ。
    pub(super) height: u32,
}

impl Shape {
    /// D3DSURFACE_DESC の八語。
    ///
    /// # 契約
    /// - 後: 形式、D3DRTYPE_SURFACE、使い道、置き場所、標本の数 0、質 0、幅、高さ @test(sake::guests d3d9init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べるだけ)
    #[flux_rs::spec(fn(Self) -> [u32; 8])]
    pub(super) const fn desc(self) -> [u32; 8] {
        [self.format, 1, self.usage, self.pool, 0, 0, self.width, self.height]
    }

    /// 1 画素が 4 バイトの画素の行の幅 (バイト)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 幅の 4 倍 @test(sake::guests d3d9init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 幅はどの値でも (収まらなければ拒む)
    #[flux_rs::spec(fn(Self) -> Result<u32, End>)]
    pub(super) fn pitch(self) -> Result<u32, End> {
        self.width.checked_mul(PIXEL).ok_or(state("面の行の幅"))
    }

    /// 画素の全てのバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 行の幅と高さの積
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
    #[flux_rs::spec(fn(Self) -> Result<u32, End>)]
    pub(super) fn bytes(self) -> Result<u32, End> {
        self.pitch()?.checked_mul(self.height).ok_or(state("面のバイト数"))
    }
}

/// 面かテクスチャの一つの段。
#[derive(Debug)]
pub(super) struct Image {
    /// 形。
    pub(super) shape: Shape,
    /// 画素。
    pub(super) pixels: Pixels,
    /// Lock しているか。
    locked: bool,
}

impl Image {
    /// 画素 `pixels` を持つ、Lock していない面。
    ///
    /// # 契約
    /// - 後: 形 `shape` と画素 `pixels` の、Lock していない面
    ///
    /// 篩型で絞らない: 形はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Shape, Pixels) -> Self)]
    pub(super) const fn new(shape: Shape, pixels: Pixels) -> Self {
        Image { shape, pixels, locked: false }
    }

    /// CPU が Lock できない色の面 (画素は 0)。
    ///
    /// # 契約
    /// - 拒む: [`Shape::bytes`] の拒むもの
    /// - 後: 画素の全て 0 の面
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 形はどの値でも (収まらなければ拒む)
    #[flux_rs::spec(fn(Shape) -> Result<Self, End>)]
    pub(super) fn hosted(shape: Shape) -> Result<Self, End> {
        let bytes = shape.bytes()?;
        Ok(Image::new(shape, Pixels::Host(vec![0; host_len(bytes)])))
    }

    /// 単独の面が持つゲストのメモリの領域の先頭。
    ///
    /// # 契約
    /// - 拒む: ゲストのメモリに置いていなければ `None`
    /// - 後: 画素の先頭の番地
    pub(super) const fn memory(&self) -> Option<Va> {
        match self.pixels {
            Pixels::Guest(base) => Some(base),
            Pixels::Host(_) | Pixels::Depth => None,
        }
    }
}

/// Lock の旗を、測った組か確かめる。
///
/// # 契約
/// - 拒む: 測っていない旗があれば `api` の `End`
/// - 後: 無いか、READONLY・NOSYSLOCK・NO_DIRTY_UPDATE か、それだけの DISCARD
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 旗はどの値でも (測っていない組は拒む)
#[flux_rs::spec(fn(&str, u32) -> Result<(), End>)]
fn known_lock(api: &'static str, flags: u32) -> Result<(), End> {
    let plain = flags & !(LOCK_READONLY | LOCK_NOSYSLOCK | LOCK_NO_DIRTY_UPDATE) == 0;
    if plain || flags == LOCK_DISCARD { Ok(()) } else { Err(unsupported(api, D3d9Case::LockFlags)) }
}

/// 面を Lock し、D3DLOCKED_RECT (行の幅と左上の画素の番地) を `out` に書く。
///
/// 実機 (guest/d3d9init.golden): Lock した面をもう一度 Lock すると D3DERR_INVALIDCALL で何も書かず、Lock できない面は
/// D3DERR_INVALIDCALL で 0 を二つ書く。
///
/// # 契約
/// - 拒む: 面でない、測っていない旗、面の外の矩形、読めない矩形、書けない出力先なら `End`
/// - 後: D3D_OK なら面は Lock され、`out` は行の幅と `rect` の左上の画素の番地。INVALIDCALL なら面は変わらない @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `out` に書く途中で止まる
/// - 順序: `out` に書いてから Lock した印を付ける
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Spot, u32, u32, u32) -> Result<u32, End>)]
pub(super) fn lock_image(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, spot: Spot, out: u32, rect: u32, flags: u32) -> Result<u32, End> {
    let image = spot.image(ctx.dll(), api)?;
    if image.locked {
        return Ok(INVALIDCALL);
    }
    let Some(base) = image.memory() else {
        put_words(ctx, api, out, &[0, 0])?;
        return Ok(INVALIDCALL);
    };
    known_lock(api, flags)?;
    let (shape, pitch) = (image.shape, image.shape.pitch()?);
    let corner = if rect == 0 {
        0
    } else {
        let part: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), Va::new(rect)).or_unsupported(api, D3d9Case::UnreadableArgs)?;
        if !lockable(&part, shape.width, shape.height) {
            return Err(unsupported(api, D3d9Case::LockOutside));
        }
        corner_offset(&part, pitch).ok_or(state("Lock の左上の画素の位置"))?
    };
    let bits = base.get().checked_add(corner).ok_or(state("Lock の左上の画素の番地"))?;
    put_words(ctx, api, out, &[pitch, bits])?;
    spot.image_mut(ctx.dll_mut(), api)?.locked = true;
    Ok(D3D_OK)
}

/// 矩形の左上の画素の、面の先頭からのバイト数。
///
/// # 契約
/// - 拒む: 左か上が負、または 32 ビットに収まらなければ `None`
/// - 後: 上の行の数と行の幅の積と、左の画素の数の 4 倍の和 @test(sake::guests d3d9init::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&Rect<i32>, u32) -> Option<u32>)]
fn corner_offset(rect: &Rect<i32>, pitch: u32) -> Option<u32> {
    let rows = u32::try_from(rect.top).ok()?.checked_mul(pitch)?;
    rows.checked_add(u32::try_from(rect.left).ok()?.checked_mul(PIXEL)?)
}

/// 面の Lock を解く。Lock していなくても D3D_OK。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 面は Lock していない @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, Spot) -> Result<u32, End>)]
pub(super) fn unlock_image(d3d: &mut D3d9, api: &'static str, spot: Spot) -> Result<u32, End> {
    let image = spot.image_mut(d3d, api)?;
    image.locked = false;
    Ok(D3D_OK)
}

/// Lock する相手。
#[derive(Clone, Copy, Debug)]
pub(super) enum Spot {
    /// 面のオブジェクト。
    Surface(u32),
    /// テクスチャのオブジェクトと、在ることを確かめた段の番号。
    Level(u32, usize),
}

impl Spot {
    /// 相手の中身。
    ///
    /// # 契約
    /// - 拒む: 面かテクスチャでないか、段が無ければ `End`
    /// - 後: 面かテクスチャの段の中身
    /// - 失敗: 何も変えない
    fn image<'a>(self, d3d: &'a D3d9, api: &'static str) -> Result<&'a Image, End> {
        match self {
            Spot::Surface(this) => d3d.image(api, this),
            Spot::Level(this, level) => d3d.texture(api, this)?.image(level).ok_or(state("Lock するテクスチャの段が無い")),
        }
    }

    /// [`Spot::image`] の書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: 面かテクスチャでないか、段が無ければ `End`
    /// - 後: 面かテクスチャの段の中身 (自らは変えない)
    /// - 変える: d3d
    /// - 失敗: 何も変えない
    fn image_mut<'a>(self, d3d: &'a mut D3d9, api: &'static str) -> Result<&'a mut Image, End> {
        match self {
            Spot::Surface(this) => d3d.image_mut(api, this),
            Spot::Level(this, level) => d3d.texture_mut(api, this)?.image_mut(level).ok_or(state("Lock するテクスチャの段が無い")),
        }
    }
}

/// 語 `words` を番地 `out` に小さい端で書く。
///
/// # 契約
/// - 拒む: 書けない場所なら `api` の `End`
/// - 後: `out` からの全ての語
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリに書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, &[u32]) -> Result<(), End>)]
pub(super) fn put_words(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, out: u32, words: &[u32]) -> Result<(), End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_unsupported(api, D3d9Case::UnwritableOut)
}

/// 番地 `from` の `N` 語。
///
/// # 契約
/// - 拒む: 読めない場所なら `api` の `End`
/// - 後: `from` からの `N` 語
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<[u32; N], End>)]
pub(super) fn get_words<const N: usize>(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, from: u32) -> Result<[u32; N], End> {
    abi::read_value(ctx.process(), ctx.env(), Va::new(from)).or_unsupported(api, D3d9Case::UnreadableArgs)
}

/// 描く先 `target` の画素を SYSTEMMEM の面 `memory` に写す (GetRenderTargetData)。
///
/// # 契約
/// - 拒む: 面でない、形式と大きさの同じ X8R8G8B8 の Lock できない面から Lock していない SYSTEMMEM の面への写しでない、または書けなければ `End`
/// - 後: `memory` の画素は `target` の画素 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn copy_to_memory(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, target: u32, memory: u32) -> Result<(), End> {
    let into = ctx.dll().image(api, memory)?;
    let (shape, base, locked) = (into.shape, into.memory(), into.locked);
    let process = ctx.process();
    let (d3d, _, env) = ctx.parts();
    let from = d3d.image(api, target)?;
    let alike = shape.format == X8R8G8B8 && from.shape == Shape { usage: from.shape.usage, pool: POOL_DEFAULT, ..shape } && shape.pool == POOL_SYSTEMMEM;
    let (Pixels::Host(pixels), Some(base), true, false) = (&from.pixels, base, alike, locked) else {
        return Err(unsupported(api, D3d9Case::CopyShape));
    };
    abi::write_bytes(process, env, base, pixels).or_unsupported(api, D3d9Case::UnwritableOut)
}
