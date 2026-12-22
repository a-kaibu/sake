//! 面とテクスチャの段の中身: 形 (D3DSURFACE_DESC・D3DVOLUME_DESC)、置き場所、Lock。
//!
//! 実機 (guest/d3d8lock.golden) の Lock は二つの作法に分かれる:
//! - テクスチャとその段の面: 矩形を確かめず、番地は左と上から計算するだけ。Lock している段の Lock は何も書かず、Unlock はいつも D3D_OK。
//!   DEFAULT でない置き場所はどの旗も受ける。
//! - 自分の中身を持つ面と立体の段: 面の外か空の矩形、Lock している面の Lock は行の幅と番地に 0 を書く。Lock していない面の Unlock は拒む。

use super::object::{Kind, Level};
use super::texture::Layout;
use super::{D3D_OK, D3d8, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;
use crate::win::geom::Rect;
use crate::win::state;

/// D3DPOOL_DEFAULT。
pub(super) const POOL_DEFAULT: u32 = 0;
/// D3DPOOL_MANAGED。
pub(super) const POOL_MANAGED: u32 = 1;
/// D3DPOOL_SYSTEMMEM。
pub(super) const POOL_SYSTEMMEM: u32 = 2;
/// D3DPOOL_SCRATCH。
pub(super) const POOL_SCRATCH: u32 = 3;

/// D3DUSAGE_RENDERTARGET。
pub(super) const USAGE_RENDERTARGET: u32 = 1;
/// D3DUSAGE_DEPTHSTENCIL。
pub(super) const USAGE_DEPTHSTENCIL: u32 = 2;

/// D3DLOCK_READONLY。
const LOCK_READONLY: u32 = 0x10;
/// D3DLOCK_NOSYSLOCK。
const LOCK_NOSYSLOCK: u32 = 0x800;
/// D3DLOCK_NOOVERWRITE。
const LOCK_NOOVERWRITE: u32 = 0x1000;
/// D3DLOCK_DISCARD。
const LOCK_DISCARD: u32 = 0x2000;
/// D3DLOCK_NO_DIRTY_UPDATE。
const LOCK_NO_DIRTY_UPDATE: u32 = 0x8000;

/// 画素の並べ方: `side` 四方の画素の塊が `bytes` バイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Packing {
    /// 塊の一辺の画素の数 (圧縮していない形式は 1)。
    pub(super) side: u32,
    /// 塊のバイト数。
    pub(super) bytes: u32,
}

/// 形式 `format` (D3DFORMAT) の画素の並べ方。
///
/// # 契約
/// - 拒む: Lock できる並びの無い形式 (深度) と無い形式なら `None`
/// - 後: 実機の行の幅から決まる塊の大きさ @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_packings)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<Packing>)]
pub(super) const fn packing(format: u32) -> Option<Packing> {
    let (side, bytes) = match format {
        27 | 28 | 41 | 50 | 52 => (1, 1),
        23..=26 | 29 | 30 | 40 | 51 | 60 | 61 | 70 | 81 | 111 | 0x3259_5559 | 0x5956_5955 => (1, 2),
        20 => (1, 3),
        21 | 22 | 31..=35 | 62..=65 | 67 | 112 | 114 => (1, 4),
        36 | 110 | 113 | 115 => (1, 8),
        116 => (1, 16),
        0x3154_5844 => (4, 8),
        0x3254_5844 | 0x3354_5844 | 0x3454_5844 | 0x3554_5844 => (4, 16),
        _ => return None,
    };
    Some(Packing { side, bytes })
}

/// 面か立体の段の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    /// 形式 (D3DFORMAT)。
    pub(super) format: u32,
    /// 使い道 (D3DUSAGE_*)。
    pub(super) usage: u32,
    /// 置き場所 (D3DPOOL)。
    pub(super) pool: u32,
    /// 標本の数 (D3DMULTISAMPLE_TYPE)。
    pub(super) samples: u32,
    /// 幅。
    pub(super) width: u32,
    /// 高さ。
    pub(super) height: u32,
    /// 奥行。面は 1。
    pub(super) depth: u32,
}

impl Shape {
    /// 塊の並びの (一行のバイト数、行の数)。行のバイト数は 4 の倍数に切り上げる。
    ///
    /// # 契約
    /// - 拒む: 並びの無い形式か、32 ビットに収まらなければ `End`
    /// - 後: 塊を単位にした行の幅と行の数 @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    #[flux_rs::spec(fn(Self) -> Result<(u32, u32), End>)]
    pub(super) fn rows(self) -> Result<(u32, u32), End> {
        let Packing { side, bytes } = packing(self.format).ok_or(state("並びの無い形式の面の行"))?;
        let pitch = self.width.div_ceil(side).checked_mul(bytes).and_then(|row| row.checked_next_multiple_of(4)).ok_or(state("面の行の幅"))?;
        Ok((pitch, self.height.div_ceil(side)))
    }

    /// 画素の全てのバイト数。
    ///
    /// # 契約
    /// - 拒む: [`Self::rows`] の拒むものか、32 ビットに収まらなければ `End`
    /// - 後: 行の幅と行の数と奥行の積 @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
    #[flux_rs::spec(fn(Self) -> Result<u32, End>)]
    pub(super) fn bytes(self) -> Result<u32, End> {
        let (pitch, rows) = self.rows()?;
        pitch.checked_mul(rows).and_then(|slice| slice.checked_mul(self.depth)).ok_or(state("面のバイト数"))
    }

    /// D3DSURFACE_DESC の八語。`size` は見せるバイト数。
    ///
    /// # 契約
    /// - 後: 形式、D3DRTYPE_SURFACE (1)、使い道、置き場所、`size`、標本の数、幅、高さ @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_descriptions)
    ///
    /// 篩型で絞らない: 語はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Self, u32) -> [u32; 8])]
    pub(super) const fn surface_desc(self, size: u32) -> [u32; 8] {
        [self.format, 1, self.usage, self.pool, size, self.samples, self.width, self.height]
    }

    /// D3DVOLUME_DESC の八語。
    ///
    /// # 契約
    /// - 拒む: [`Self::bytes`] の拒むもの
    /// - 後: 形式、D3DRTYPE_VOLUME (2)、使い道、置き場所、バイト数、幅、高さ、奥行 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_descriptions)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Self) -> Result<[u32; 8], End>)]
    pub(super) fn volume_desc(self) -> Result<[u32; 8], End> {
        Ok([self.format, 2, self.usage, self.pool, self.bytes()?, self.width, self.height, self.depth])
    }

    /// 面の全ての矩形。
    ///
    /// # 契約
    /// - 後: 左上が 0 で、右下が幅と高さ @test(sake::guests d3d8lock::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Self) -> Rect<u32>)]
    pub(super) const fn bounds(self) -> Rect<u32> {
        Rect { left: 0, top: 0, right: self.width, bottom: self.height }
    }

    /// 全ての画素の範囲。
    ///
    /// # 契約
    /// - 後: 全ての矩形の、0 から奥行まで @test(sake::guests d3d8reset::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Self) -> Area)]
    pub(super) const fn area(self) -> Area {
        Area { rect: self.bounds(), front: 0, back: self.depth }
    }
}

/// 画素の置き場所。
#[derive(Debug)]
pub(super) enum Place {
    /// CPU が Lock できる: ゲストのメモリの先頭の番地。
    Guest(Va),
    /// CPU が Lock できない色の面: [`Shape::rows`] の行を詰めた画素。
    Host(Vec<u8>),
    /// CPU が Lock できない深度の面: 画素ごとの、深度 (上の 24 ビット) とステンシル (下の 8 ビット)。
    Depth(Vec<u32>),
}

/// 面かテクスチャの一つの段。
#[derive(Debug)]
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
    ///
    /// 篩型で絞らない: 語はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Shape, Place) -> Self)]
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
    #[flux_rs::spec(fn(Shape) -> Result<Self, End>)]
    pub(super) fn hosted(shape: Shape) -> Result<Self, End> {
        let len = shape.bytes()?;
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
    #[flux_rs::spec(fn(Shape) -> Result<Self, End>)]
    pub(super) fn buried(shape: Shape) -> Result<Self, End> {
        let count = shape.width.checked_mul(shape.height).ok_or(state("深度の面の画素の数"))?;
        Ok(Image::new(shape, Place::Depth(vec![0; host_len(count)])))
    }

    /// ゲストのメモリの先頭。
    ///
    /// # 契約
    /// - 拒む: CPU が Lock できない面なら `None`
    /// - 後: 先頭の番地 @test(sake::guests d3d8lock::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Option<Va>)]
    pub(super) const fn base(&self) -> Option<Va> {
        match self.place {
            Place::Guest(base) => Some(base),
            Place::Host(_) | Place::Depth(_) => None,
        }
    }
}

/// Lock の作法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Manner {
    /// テクスチャとその段の面。
    Loose,
    /// 立体のテクスチャとその段。
    Boxed,
    /// 自分の中身を持つ面。
    Strict,
}

/// 旗 `flags` を置き場所 `pool` の面が受けるか。
///
/// # 契約
/// - 後: 平らか立方体のテクスチャで DEFAULT でなければいつも真。他は知られた旗だけで、DISCARD は動的なテクスチャの読むだけでない Lock、NOOVERWRITE は DISCARD と一緒のときだけ真 @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_lock_flags)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(Manner, u32, u32) -> bool)]
pub(super) const fn takes_flags(manner: Manner, pool: u32, flags: u32) -> bool {
    let common = LOCK_READONLY | LOCK_NOSYSLOCK | LOCK_NO_DIRTY_UPDATE;
    match (manner, pool, flags & LOCK_DISCARD) {
        (Manner::Loose, POOL_MANAGED.., _) => true,
        (Manner::Loose | Manner::Boxed, POOL_DEFAULT, LOCK_DISCARD) => flags & !(LOCK_NOSYSLOCK | LOCK_NO_DIRTY_UPDATE | LOCK_NOOVERWRITE | LOCK_DISCARD) == 0,
        (Manner::Loose | Manner::Boxed | Manner::Strict, _, _) => flags & !common == 0,
    }
}

/// Lock する範囲: 矩形と、立体の手前と奥。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Span {
    /// 矩形。
    pub(super) rect: Rect<i32>,
    /// 手前。
    pub(super) front: i32,
    /// 奥。
    pub(super) back: i32,
}

/// 画素の範囲: 矩形と、立体の手前と奥 (面は 0 と 1)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Area {
    /// 矩形。
    pub(super) rect: Rect<u32>,
    /// 手前。
    pub(super) front: u32,
    /// 奥 (含まない)。
    pub(super) back: u32,
}

impl Span {
    /// 形 `shape` の中の部分。
    ///
    /// # 契約
    /// - 拒む: 形の中に画素が無ければ `None`
    /// - 後: 端を形の中へ寄せた範囲 @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8reset::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (中へ寄せるだけ)
    #[flux_rs::spec(fn(&Self, Shape) -> Option<Area>)]
    pub(super) fn within(&self, shape: Shape) -> Option<Area> {
        let clamp = |at: i32, end: u32| at.max(0).cast_unsigned().min(end);
        let Rect { left, top, right, bottom } = self.rect;
        let rect = Rect { left: clamp(left, shape.width), top: clamp(top, shape.height), right: clamp(right, shape.width), bottom: clamp(bottom, shape.height) };
        let (front, back) = (clamp(self.front, shape.depth), clamp(self.back, shape.depth));
        (!rect.is_empty() && front < back).then_some(Area { rect, front, back })
    }

    /// 面の外へ出ず、塊の境に合う、空でない範囲か。
    ///
    /// # 契約
    /// - 後: 左・上・手前が 0 以上、右・下・奥が形の中で、どの向きにも長さがあり、端は塊の境か形の端なら真 @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_spans)
    ///
    /// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
    #[flux_rs::spec(fn(&Self, Shape) -> bool)]
    pub(super) fn fits(&self, shape: Shape) -> bool {
        let side = packing(shape.format).map_or(1, |packing| packing.side);
        let along = |from: i32, to: i32, end: u32| match (u32::try_from(from), u32::try_from(to)) {
            (Ok(from), Ok(to)) => from < to && to <= end && from.is_multiple_of(side) && (to.is_multiple_of(side) || to == end),
            _ => false,
        };
        let deep = matches!((u32::try_from(self.front), u32::try_from(self.back)), (Ok(front), Ok(back)) if front < back && back <= shape.depth);
        along(self.rect.left, self.rect.right, shape.width) && along(self.rect.top, self.rect.bottom, shape.height) && deep
    }

    /// 範囲の左・上・手前の、面の先頭からのバイト数。
    ///
    /// # 契約
    /// - 拒む: [`Shape::rows`] の拒むもの
    /// - 後: 塊の番号 (0 の方へ切り捨てる) に、奥行・行・塊のバイト数を掛けた和 (32 ビットで回る) @test(sake::guests d3d8lock::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
    #[flux_rs::spec(fn(&Self, Shape) -> Result<u32, End>)]
    fn offset(&self, shape: Shape) -> Result<u32, End> {
        let Packing { side, bytes } = packing(shape.format).ok_or(state("並びの無い形式の Lock"))?;
        let (pitch, rows) = shape.rows()?;
        let part = |at: i32, step: u32, unit: u32| i64::from(at).checked_div(i64::from(step)).map(|index| index.wrapping_mul(i64::from(unit))).ok_or(state("塊の一辺が 0"));
        let slice = pitch.checked_mul(rows).ok_or(state("立体の一枚のバイト数"))?;
        let total = part(self.rect.left, side, bytes)?.wrapping_add(part(self.rect.top, side, pitch)?).wrapping_add(part(self.front, 1, slice)?);
        let [a, b, c, d, ..] = total.to_le_bytes();
        Ok(u32::from_le_bytes([a, b, c, d]))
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
    #[flux_rs::spec(fn(Self, &D3d8) -> Option<Level>)]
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
    #[flux_rs::spec(fn(Self, &D3d8, &str) -> Result<(&Image, Manner), End>)]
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
    let Some(base) = base.filter(|_| !locked && takes_flags(manner, shape.pool, flags) && (manner == Manner::Loose || part == 0 || span.fits(shape))) else {
        put_words(ctx, api, out, &words(0, 0, 0))?;
        return Ok(INVALIDCALL);
    };
    let (pitch, rows) = shape.rows()?;
    let slice = pitch.checked_mul(rows).ok_or(state("立体の一枚のバイト数"))?;
    let bits = base.get().wrapping_add(span.offset(shape)?);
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
    let len = host_len(image.shape.bytes()?);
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

/// 画素の並び `from` の塊の矩形を `into` へ写す。行の幅は (元、先)。
///
/// # 契約
/// - 拒む: 並びの外へ出れば `None`
/// - 後: `into` の `at` (行の先頭からのバイト、行) から、`from` の `part` (バイトの矩形) の写し @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: into
/// - 失敗: 変えうる into — 途中の行まで写して止まる
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(&[u8], &mut [u8], (u32, u32), Rect<u32>, (u32, u32)) -> Option<()>)]
pub(super) fn copy_rows(from: &[u8], into: &mut [u8], pitches: (u32, u32), part: Rect<u32>, at: (u32, u32)) -> Option<()> {
    let width = host_len(part.right.checked_sub(part.left)?);
    for row in 0..part.bottom.checked_sub(part.top)? {
        let source = host_len(part.top.checked_add(row)?.checked_mul(pitches.0)?.checked_add(part.left)?);
        let target = host_len(at.1.checked_add(row)?.checked_mul(pitches.1)?.checked_add(at.0)?);
        into.get_mut(target..target.checked_add(width)?)?.copy_from_slice(from.get(source..source.checked_add(width)?)?);
    }
    Some(())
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
#[flux_rs::spec(fn(&Kind, Shape) -> Result<u32, End>)]
pub(super) fn shown_size(kind: &Kind, shape: Shape) -> Result<u32, End> {
    match (kind, shape.usage) {
        (Kind::Surface(_), USAGE_RENDERTARGET | USAGE_DEPTHSTENCIL) => Ok(0),
        _ => shape.bytes(),
    }
}
