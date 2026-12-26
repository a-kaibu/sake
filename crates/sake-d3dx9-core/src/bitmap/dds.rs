//! DDS の段。ファイルの段はそのままテクスチャの段に読み、無い段は一つ上の段から作る (guest/d3dxtexdds.golden)。
//!
//! 見出しの 128 バイトの後に、面ごとに段が上から詰めて並ぶ。立体の段は奥行きの面が順に続き、キューブは面 0 から 5 が順に続く。

use sake_geom::Size;

use super::{Bitmap, Unread};
use crate::dxt::Codec;
use crate::image::{FileFormat, Info, Resource};
use crate::load::Format;

/// 見出しのバイト数。
const HEADER: usize = 128;
/// D3DX_DEFAULT。
const DEFAULT: u32 = 0xFFFF_FFFF;
/// D3DX_SKIP_DDS_MIP_LEVELS の、飛ばす段の数の位置と幅。
const SKIP_SHIFT: u32 = 26;
const SKIP_BITS: u32 = 0x1F;

/// 下の段のフィルタの指定を分けた物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MipFilter {
    /// 読み飛ばすファイルの段の数。
    pub skip: u32,
    /// 段を作るフィルタ。
    pub filter: u32,
}

impl MipFilter {
    /// `info` の画像に頼んだ下の段のフィルタ `asked`。DDS でなければ分けない。
    ///
    /// # 契約
    /// - 後: DDS の D3DX_DEFAULT でない指定は、26 から 30 の桁が飛ばす段の数で、残りがフィルタ @test(sake::guests d3dxtexdds::the_default_host_matches_windows) @test(only_dds_skips_levels)
    ///
    /// 篩型で絞らない: どの値でも (桁を分けるだけ)
    #[must_use]
    pub const fn read(info: Info, asked: u32) -> MipFilter {
        if matches!(info.file, FileFormat::Dds) && asked != DEFAULT {
            MipFilter { skip: asked >> SKIP_SHIFT & SKIP_BITS, filter: asked & !(SKIP_BITS << SKIP_SHIFT) }
        } else {
            MipFilter { skip: 0, filter: asked }
        }
    }

    /// テクスチャの `level` 段目に読むファイルの段。
    ///
    /// # 契約
    /// - 後: 飛ばす段を足した番号で、32 ビットを超えるなら最大の値 @test(a_level_is_shifted_by_the_skipped_ones)
    ///
    /// 篩型で絞らない: どの段でも (足して止める)
    #[must_use]
    pub const fn level(self, level: u32) -> u32 {
        self.skip.saturating_add(level)
    }
}

/// `info` の画像の上から `level` 段を除いた残りの情報。残る段が無ければ `None`。
///
/// # 契約
/// - 拒む: `level` がファイルの段の数以上なら `None`
/// - 後: 辺は段ごとに半分で 1 より小さくならず、段の数は `level` だけ減る @test(sake::guests d3dxtexdds::the_default_host_matches_windows) @test(dropping_levels_halves_the_sides)
///
/// 篩型で絞らない: どの段でも (無ければ `None`)
#[must_use]
pub fn below(info: Info, level: u32) -> Option<Info> {
    let mips = info.mips.checked_sub(level).filter(|left| *left > 0)?;
    let side = |side: u32| side.unbounded_shr(level).max(side.min(1));
    Some(Info { width: side(info.width), height: side(info.height), depth: side(info.depth), mips, ..info })
}

/// キューブの面の数。
const FACES: u32 = 6;

/// 読む面と段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// キューブの面 (他は 0)。
    pub face: u32,
    /// 段。
    pub level: u32,
}

/// `info` の読んだ DDS の `data` の段 `level` の画素。
///
/// # 契約
/// - 拒む: 扱う形式 (画素ごとか DXT の塊) でなければ `Unmeasured`、無い段と画素の足りない段は `Broken` @test(levels_follow_each_other)
/// - 後: その段の一枚目を行の間を詰めたまま返す (DXT は塊のまま) @test(sake::guests d3dxtexdds::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub fn level(data: &[u8], info: Info, level: u32) -> Result<Bitmap, Unread> {
    read(data, info, Place { face: 0, level }, Depth::First)
}

/// `info` の読んだ DDS の `data` の面と段 `at` の画素。立体は奥行きの面を順に詰める。
///
/// # 契約
/// - 拒む: [`level`] と同じ。無い面は `Broken` @test(faces_follow_each_other)
/// - 後: 面の前の段をすべて飛ばした所から読む @test(faces_follow_each_other) @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub fn place(data: &[u8], info: Info, at: Place) -> Result<Bitmap, Unread> {
    read(data, info, at, Depth::Whole)
}

/// 読む奥行き。
#[derive(Clone, Copy)]
enum Depth {
    First,
    Whole,
}

fn read(data: &[u8], info: Info, Place { face, level }: Place, depth: Depth) -> Result<Bitmap, Unread> {
    let faces = if info.resource == Resource::Cube { FACES } else { 1 };
    if face >= faces {
        return Err(Unread::Broken);
    }
    let blocks = Codec::from_code(info.format);
    let format = match blocks {
        Some(_) => Format::A8R8G8B8,
        None => Format::from_code(info.format).ok_or(Unread::Unmeasured)?,
    };
    let found = below(info, level).ok_or(Unread::Broken)?;
    let slice = |info: Info| match blocks {
        Some(codec) => codec.level_bytes(Size { width: info.width, height: info.height }),
        None => u64::from(info.width).saturating_mul(u64::from(info.height)).saturating_mul(u64::from(format.bytes())),
    };
    let slices = |info: Info| if info.resource == Resource::Volume { u64::from(info.depth) } else { 1 };
    let sized = |level: u32| below(info, level).map(|info| slice(info).saturating_mul(slices(info))).ok_or(Unread::Broken);
    let mut chain = 0u64;
    for each in 0..info.mips {
        chain = chain.saturating_add(sized(each)?);
    }
    let mut at = u64::try_from(HEADER).map_err(|_| Unread::Broken)?.saturating_add(chain.saturating_mul(u64::from(face)));
    for above in 0..level {
        at = at.saturating_add(sized(above)?);
    }
    let from = usize::try_from(at).map_err(|_| Unread::Broken)?;
    let count = match depth {
        Depth::First => 1,
        Depth::Whole => slices(found),
    };
    let length = usize::try_from(slice(found).saturating_mul(count)).map_err(|_| Unread::Broken)?;
    let to = from.checked_add(length).ok_or(Unread::Broken)?;
    let bytes = data.get(from..to).ok_or(Unread::Broken)?.to_vec();
    Ok(Bitmap { format, bytes, indexed: None, blocks })
}

#[cfg(test)]
mod tests;
