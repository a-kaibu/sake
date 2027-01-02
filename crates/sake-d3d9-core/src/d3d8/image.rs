//! 面と立体の段の形と、Lock の範囲と旗、行の写し。ゲストのメモリも実行の文脈も知らない。

mod shape;
#[cfg(test)]
mod tests;

pub use self::shape::Shape;

use sake_num::{Absent, OrAbsent as _};
use super::texture::USAGE_DYNAMIC;
use sake_raster::geom::{Point, Rect};
use sake_save::Save;

/// D3DPOOL_DEFAULT。
pub const POOL_DEFAULT: u32 = 0;
/// D3DPOOL_MANAGED。
pub const POOL_MANAGED: u32 = 1;
/// D3DPOOL_SYSTEMMEM。
pub const POOL_SYSTEMMEM: u32 = 2;
/// D3DPOOL_SCRATCH。
pub const POOL_SCRATCH: u32 = 3;

/// D3DFMT_D16_LOCKABLE。深度の面の形式で CPU が Lock できるのはこれだけ。
pub const D16_LOCKABLE: u32 = 70;
/// D3DUSAGE_RENDERTARGET。
pub const USAGE_RENDERTARGET: u32 = 1;
/// D3DUSAGE_DEPTHSTENCIL。
pub const USAGE_DEPTHSTENCIL: u32 = 2;

/// D3DLOCK_READONLY。
pub const LOCK_READONLY: u32 = 0x10;
/// D3DLOCK_NOSYSLOCK。
pub const LOCK_NOSYSLOCK: u32 = 0x800;
/// D3DLOCK_NOOVERWRITE。
pub const LOCK_NOOVERWRITE: u32 = 0x1000;
/// D3DLOCK_DISCARD。
pub const LOCK_DISCARD: u32 = 0x2000;
/// D3DLOCK_NO_DIRTY_UPDATE。
pub const LOCK_NO_DIRTY_UPDATE: u32 = 0x8000;

/// 画素の並べ方: `side` 四方の画素の塊が `bytes` バイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packing {
    /// 塊の一辺の画素の数 (圧縮していない形式は 1)。
    pub side: u32,
    /// 塊のバイト数。
    pub bytes: u32,
}

/// 形式 `format` (D3DFORMAT) の画素の並べ方。
///
/// # 契約
/// - 拒む: Lock できる並びの無い形式 (深度) と無い形式なら `None`
/// - 後: 実機の行の幅から決まる塊の大きさ @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8formless::the_default_host_matches_windows) @kani(d3d8_packings)
#[must_use]
pub const fn packing(format: u32) -> Option<Packing> {
    let (side, bytes) = match format {
        27 | 28 | 41 | 50 | 52 | 92 => (1, 1),
        23..=26 | 29 | 30 | 40 | 51 | 60 | 61 | 70 | 81 | 91 | 111 | 0x3259_5559 | 0x5956_5955 => (1, 2),
        20 => (1, 3),
        21 | 22 | 31..=35 | 62..=65 | 67 | 112 | 114 | 0x5655_5941 => (1, 4),
        36 | 110 | 113 | 115 => (1, 8),
        116 => (1, 16),
        0x3154_5844 => (4, 8),
        0x3254_5844 | 0x3354_5844 | 0x3454_5844 | 0x3554_5844 => (4, 16),
        _ => return None,
    };
    Some(Packing { side, bytes })
}

/// Lock の作法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    /// テクスチャとその段の面。
    Loose,
    /// 立体のテクスチャとその段。
    Boxed,
    /// 自分の中身を持つ面。
    Strict,
}

/// Lock の旗 (D3DLOCK_*)。
#[derive(Clone, Copy, Debug)]
pub struct LockFlags(pub u32);

/// Lock するものが何の中にあるか。`first` は初めの面の段 0 か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// 自分の中身を持つ面。
    Own,
    /// 平らなテクスチャの段。
    Flat {
        /// 段 0 か。
        first: bool,
    },
    /// 立方体の面の段と、立体の段。
    Solid {
        /// 初めの面の段 0 か。
        first: bool,
    },
}

/// 旗 `flags` を、`held` の中の形 `shape` が受けるか。
///
/// # 契約
/// - 後: 平らなテクスチャで DEFAULT でなければいつも真。他は READONLY・NOSYSLOCK・NO_DIRTY_UPDATE の組か、初めの段への DISCARD と READONLY でない旗の組 (立方体と立体は動的なものだけ) なら真 @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8newtex::the_default_host_matches_windows) @kani(d3d8_lock_flags)
#[must_use]
pub const fn takes_flags(held: Held, shape: Shape, LockFlags(flags): LockFlags) -> bool {
    let plain = flags & !(LOCK_READONLY | LOCK_NOSYSLOCK | LOCK_NO_DIRTY_UPDATE) == 0;
    let discards = flags & LOCK_DISCARD != 0 && flags & LOCK_READONLY == 0;
    match held {
        Held::Own => plain,
        Held::Flat { first } => shape.pool != POOL_DEFAULT || plain || (first && discards),
        Held::Solid { first } => plain || (first && discards && shape.usage & USAGE_DYNAMIC != 0),
    }
}

/// Lock する範囲: 矩形と、立体の手前と奥。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 矩形。
    pub rect: Rect<i32>,
    /// 手前。
    pub front: i32,
    /// 奥。
    pub back: i32,
}

/// 画素の範囲: 矩形と、立体の手前と奥 (面は 0 と 1)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Area {
    /// 矩形。
    pub rect: Rect<u32>,
    /// 手前。
    pub front: u32,
    /// 奥 (含まない)。
    pub back: u32,
}

impl Span {
    /// 形 `shape` の中の部分。
    ///
    /// # 契約
    /// - 拒む: 形の中に画素が無ければ `None`
    /// - 後: 端を形の中へ寄せた範囲 @test(sake::guests d3d8lock::the_default_host_matches_windows) @test(sake::guests d3d8reset::the_default_host_matches_windows)
    #[must_use]
    pub fn within(&self, shape: Shape) -> Option<Area> {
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
    #[must_use]
    pub fn fits(&self, shape: Shape) -> bool {
        let side = packing(shape.format).map(|packing| packing.side).absent(Absent::NotFound, 1);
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
    /// - 拒む: [`Shape::rows`] の拒むものか、一枚のバイト数が 32 ビットに収まらなければ `None`
    /// - 後: 塊の番号 (0 の方へ切り捨てる) に、奥行・行・塊のバイト数を掛けた和 (32 ビットで回る) @test(sake_d3d9_core::d3d8::image) @test(sake::guests d3d8lock::the_default_host_matches_windows)
    fn offset(&self, shape: Shape) -> Option<u32> {
        let Packing { side, bytes } = packing(shape.format)?;
        let (pitch, rows) = shape.rows()?;
        let part = |at: i32, step: u32, unit: u32| i64::from(at).checked_div(i64::from(step)).map(|index| index.wrapping_mul(i64::from(unit)));
        let slice = pitch.checked_mul(rows)?;
        let total = part(self.rect.left, side, bytes)?.wrapping_add(part(self.rect.top, side, pitch)?).wrapping_add(part(self.front, 1, slice)?);
        let [a, b, c, d, ..] = total.to_le_bytes();
        Some(u32::from_le_bytes([a, b, c, d]))
    }

    /// 番地 `base` から画素の並ぶ形 `shape` の面の、この範囲の Lock が書く値。
    ///
    /// # 契約
    /// - 拒む: [`Self::offset`] の拒むもの
    /// - 後: 行の幅、一枚のバイト数、`base` に範囲の始まりを足した番地 (32 ビットで回る) @test(sake_d3d9_core::d3d8::image) @test(sake::guests d3d8lock::the_default_host_matches_windows)
    #[must_use]
    pub fn placed(&self, shape: Shape, base: u32) -> Option<Placed> {
        let (pitch, rows) = shape.rows()?;
        Some(Placed { pitch, slice: pitch.checked_mul(rows)?, bits: base.wrapping_add(self.offset(shape)?) })
    }
}

/// Lock が D3DLOCKED_RECT か D3DLOCKED_BOX に書く値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// 行の幅 (バイト)。
    pub pitch: u32,
    /// 一枚のバイト数。
    pub slice: u32,
    /// Lock した範囲の始まりの番地。
    pub bits: u32,
}

/// 行の写しの元と置き方。
#[derive(Clone, Copy, Debug)]
pub struct Copying<'a> {
    /// 元の画素の並び。
    pub from: &'a [u8],
    /// 元の行の幅 (バイト)。
    pub from_pitch: u32,
    /// 先の行の幅 (バイト)。
    pub into_pitch: u32,
    /// 元の写す矩形: 横は行の先頭からのバイト、縦は行。
    pub part: Rect<u32>,
    /// 先の左上: 横は行の先頭からのバイト、縦は行。
    pub at: Point<u32>,
}

impl Copying<'_> {
    /// 画素の並びの塊の矩形を `into` へ写す。
    ///
    /// # 契約
    /// - 拒む: 並びの外へ出れば `None`
    /// - 後: `into` の `at` から、`from` の `part` の写し。他のバイトは変えない @test(sake_d3d9_core::d3d8::image) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
    /// - 失敗: 変えうる into — 途中の行まで写して止まる
    pub fn onto(self, into: &mut [u8]) -> Option<()> {
        let Copying { from, from_pitch, into_pitch, part, at } = self;
        let width = usize::try_from(part.right.checked_sub(part.left)?).ok()?;
        for row in 0..part.bottom.checked_sub(part.top)? {
            let source = usize::try_from(part.top.checked_add(row)?.checked_mul(from_pitch)?.checked_add(part.left)?).ok()?;
            let target = usize::try_from(at.y.checked_add(row)?.checked_mul(into_pitch)?.checked_add(at.x)?).ok()?;
            into.get_mut(target..target.checked_add(width)?)?.copy_from_slice(from.get(source..source.checked_add(width)?)?);
        }
        Some(())
    }
}
