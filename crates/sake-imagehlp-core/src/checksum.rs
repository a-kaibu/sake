//! 実行ファイルの検査和: 16 ビットの語の和の桁上がりを足し戻したもの。

use sake_num::{Absent, OrAbsent as _};
use sake_pe::u32_at;

/// 検査和を作れない像。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    /// 検査和の欄の前で終わる像。
    HeaderCutShort,
    /// 奇数の番地の見出しと奇数の長さの像。
    OddHeaderAndLength,
}

/// DOS の見出しのバイト数。
const DOS_SIZE: usize = 0x40;

/// 実行ファイルの見出しの位置の欄。
pub const NEW_HEADER: usize = 0x3C;

/// 見出しの版の欄の、見出しからの位置 (印と FILE_HEADER の後)。
const MAGIC: usize = 0x18;

/// 検査和の欄の、見出しからの位置。
pub const FIELD: usize = 0x58;

/// 像の見出しの見つけ方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Header {
    /// 見出しが無い。
    Missing,
    /// 見出しの版が 32 ビットでも 64 ビットでもない。
    Unknown,
    /// 見出しの位置。
    Found(usize),
}

/// 像 `image` の見出し。
///
/// # 契約
/// - 後: `MZ` と、像の中に FILE_HEADER より後ろまである `PE\0\0` があれば、版で分けた位置。他は `Missing` @kani(checksum_headers_stay_inside)
///
/// 篩型で絞らない: 像はどのバイトの並びでも (読むだけ)
#[must_use]
pub fn header(image: &[u8]) -> Header {
    if image.len() < DOS_SIZE || !image.starts_with(b"MZ") {
        return Header::Missing;
    }
    let Some(at) = u32_at(image, NEW_HEADER).and_then(|at| usize::try_from(at).ok()) else { return Header::Missing };
    if u32_at(image, at) != Some(0x4550) {
        return Header::Missing;
    }
    let Some(magic) = at.checked_add(MAGIC).filter(|magic| *magic < image.len()) else { return Header::Missing };
    let low = image.get(magic).copied();
    let high = image.get(magic.saturating_add(1)).copied();
    if matches!((low, high), (Some(0x0B), Some(0x01 | 0x02) | None)) { Header::Found(at) } else { Header::Unknown }
}

/// 和 `sum` に、`bytes` の 16 ビットの語を足して桁上がりを足し戻す。奇数の終わりの 1 バイトは下の桁。
///
/// # 契約
/// - 後: 1 の補数の和 (16 ビットに収まる) @kani(checksum_order)
///
/// 篩型で絞らない: バイトはどの値でも (足すだけ)
#[must_use]
pub fn summed(sum: u32, bytes: &[u8]) -> u32 {
    let mut sum = sum;
    for pair in bytes.chunks(2) {
        let low = u32::from(pair.first().copied().absent(Absent::PastEnd, 0));
        let high = u32::from(pair.get(1).copied().absent(Absent::PastEnd, 0));
        sum = folded(sum.wrapping_add(low | (high << 8)));
    }
    sum
}

/// 桁上がりを一度足し戻す。
///
/// # 契約
/// - 後: 上の 16 ビットを下の 16 ビットに足した値 @kani(checksum_order)
///
/// 篩型で絞らない: 語はどの値でも (足すだけ)
const fn folded(sum: u32) -> u32 {
    (sum & 0xFFFF).wrapping_add(sum >> 16)
}

/// 見出しの位置が `at` の像 `image` の、検査和の欄を除いた和。
///
/// # 契約
/// - 拒む: 欄の前で終わる像は `HeaderCutShort`、奇数の位置で奇数の長さの像は `OddHeaderAndLength`
/// - 後: 欄の前の語、欄の後の語の和。奇数の位置なら、欄の直前と像の終わりの半端なバイトを足さない @kani(checksum_ignores_its_field)
///
/// 篩型で絞らない: 位置はどの値でも (像の外は拒む)
pub fn image_sum(image: &[u8], at: usize) -> Result<u32, Cut> {
    let field = at.saturating_add(FIELD);
    let odd = at & 1 == 1;
    if odd && image.len() & 1 == 1 {
        return Err(Cut::OddHeaderAndLength);
    }
    let before = image.get(..if odd { field.saturating_sub(1) } else { field }).ok_or(Cut::HeaderCutShort)?;
    let mut after = image.get(field.saturating_add(4)..).ok_or(Cut::HeaderCutShort)?;
    if odd && let Some((_, whole)) = after.split_last() {
        after = whole;
    }
    Ok(summed(summed(0, before), after))
}

/// CheckSumMappedFile が書く二つの検査和と返す番地。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sums {
    /// 欄の検査和。
    pub stored: u32,
    /// 計算した検査和 (長さを足したもの)。
    pub computed: u32,
    /// 返す見出しの番地。
    pub header: u32,
}

/// 写された像の番地と長さ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mapped {
    /// 像の番地。
    pub base: u32,
    /// 呼び手の言う長さ。
    pub length: u32,
}

/// `mapped` の番地と長さの像 `image` の答え。
///
/// # 契約
/// - 拒む: [`image_sum`] の拒む像と、欄か見出しの位置の欄を読めない像 (`HeaderCutShort`)
/// - 後: 見出しが無ければ 0 と全ての語の和に長さを足したもので番地 0、知らない版なら全て 0、他は欄の値と [`image_sum`] に長さを足したもので見出しの番地 @test(sake::guests checksum::the_default_host_matches_windows)
///
/// 篩型で絞らない: 像はどのバイトの並びでも (読むだけ)
pub fn sums(image: &[u8], Mapped { base, length }: Mapped) -> Result<Sums, Cut> {
    Ok(match header(image) {
        Header::Missing => Sums { stored: 0, computed: summed(0, image).wrapping_add(length), header: 0 },
        Header::Unknown => Sums { stored: 0, computed: 0, header: 0 },
        Header::Found(place) => {
            let computed = image_sum(image, place)?.wrapping_add(length);
            let stored = u32_at(image, place.saturating_add(FIELD)).ok_or(Cut::HeaderCutShort)?;
            let offset = u32_at(image, NEW_HEADER).ok_or(Cut::HeaderCutShort)?;
            Sums { stored, computed, header: base.wrapping_add(offset) }
        }
    })
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
