//! Exif の TIFF の塊の読み方と、色の空間の項目。
//!
//! 全て Windows 実機 (guest/wicctx.golden) で測った。

use crate::file::{Color, Fault, Profiles};

pub(super) const SHORT: u16 = 3;
pub(super) const LONG: u16 = 4;
const BYTE: u16 = 1;
/// Windows に組み込みのプロファイルになる色の空間。
const ADOBE: u32 = 2;
const EXIF: u16 = 0x8769;
const UNDEFINED: u16 = 7;
const ICC_PROFILE: u16 = 34675;
const COLOR_SPACE: u16 = 0xa001;

/// TIFF の塊と、数の並び。
#[derive(Clone, Copy)]
pub(super) struct Tiff<'data> {
    pub(super) data: &'data [u8],
    little: bool,
}

impl<'data> Tiff<'data> {
    /// 並びの名乗り (`II` か `MM`) のある塊。
    pub(super) fn ordered(data: &'data [u8]) -> Option<Tiff<'data>> {
        let little = match data.first_chunk::<2>()? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        Some(Tiff { data, little })
    }

    pub(super) fn short(self, at: usize) -> Option<u16> {
        let bytes = *self.data.get(at..)?.first_chunk()?;
        Some(if self.little { u16::from_le_bytes(bytes) } else { u16::from_be_bytes(bytes) })
    }

    pub(super) fn long(self, at: usize) -> Option<u32> {
        let bytes = *self.data.get(at..)?.first_chunk()?;
        Some(if self.little { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) })
    }

    pub(super) fn size(self, at: usize) -> Option<usize> {
        usize::try_from(self.long(at)?).ok()
    }

    /// 位置 `ifd` の IFD の、番号 `tag` で型が `kind` の初めの項目の位置。
    pub(super) fn entry(self, ifd: usize, tag: u16, kind: u16) -> Option<usize> {
        let count = usize::from(self.short(ifd)?);
        for index in 0..count {
            let entry = ifd.saturating_add(2).saturating_add(index.saturating_mul(12));
            if self.short(entry)? == tag {
                return (self.short(entry.saturating_add(2))? == kind).then_some(entry);
            }
        }
        None
    }
}

/// 位置 `ifd` の IFD の色の空間の項目の値。項目が無ければ `None`。
fn space(tiff: Tiff<'_>, ifd: usize) -> Option<Color> {
    let count = usize::from(tiff.short(ifd)?);
    let entry = (0..count).map(|index| ifd.saturating_add(2).saturating_add(index.saturating_mul(12))).find(|&entry| tiff.short(entry) == Some(COLOR_SPACE))?;
    let value = entry.saturating_add(8);
    // 値が一つの整数のときだけ測った。LONG は下の 16 ビット。
    let number = match (tiff.short(entry.saturating_add(2)), tiff.long(entry.saturating_add(4))) {
        (Some(SHORT), Some(1)) => tiff.short(value).map(u32::from),
        (Some(LONG), Some(1)) => tiff.long(value).map(|long| long & 0xffff),
        (Some(BYTE), Some(1)) => tiff.data.get(value).copied().map(u32::from),
        _ => None,
    };
    Some(match number {
        Some(ADOBE) | None => Color::Unheld,
        Some(number) => Color::Exif(number),
    })
}

/// TIFF のファイルの、位置 `ifd` のページの持つ色を並び順に。ICC プロファイル (型 UNDEFINED) の次に Exif の色の空間。
///
/// # 契約
/// - 後: 型の違う札と、読めない Exif の IFD の色は持たない @test(tiff_pages_list_their_colors) @test(sake::guests wictifce::the_default_host_matches_windows)
pub fn page_colors(data: &[u8], ifd: usize) -> Vec<Color> {
    let Some(tiff) = Tiff::ordered(data) else { return Vec::new() };
    let profile = tiff.entry(ifd, ICC_PROFILE, UNDEFINED).and_then(|entry| {
        let length = tiff.size(entry.saturating_add(4))?;
        let value = entry.saturating_add(8);
        let start = if length <= 4 { value } else { tiff.size(value)? };
        data.get(start..start.checked_add(length)?)
    });
    let exif = tiff.entry(ifd, EXIF, LONG).and_then(|entry| tiff.size(entry.saturating_add(8)));
    let space = exif.filter(|&at| at != 0).and_then(|at| space(tiff, at));
    profile.map(|bytes| Color::Profile(bytes.to_vec())).into_iter().chain(space).collect()
}

/// `Exif` の後の TIFF の塊の、Exif の IFD の色の空間。
///
/// # Errors
///
/// 読めない塊への Windows の答え ([`Profiles::Broken`])、測っていない作りは [`Profiles::Unmeasured`]。
///
/// # 契約
/// - 後: 初めの IFD までが読めれば、Exif の IFD を指す LONG の項目の先の色の空間 @test(sake::guests wicctx::the_default_host_matches_windows) @test(broken_blocks_answer)
pub fn color_space(data: &[u8]) -> Result<Option<Color>, Profiles> {
    let broken = |fault| Profiles::Broken(fault);
    if data.len() < 2 {
        return Err(broken(Fault::Short));
    }
    let tiff = Tiff::ordered(data).ok_or(broken(Fault::MetadataHeader))?;
    if tiff.short(2).ok_or(broken(Fault::Short))? != 42 {
        return Err(broken(Fault::MetadataHeader));
    }
    let first = tiff.size(4).ok_or(broken(Fault::Short))?;
    if first == 0 {
        return Err(broken(Fault::Pixels));
    }
    if first >= data.len() {
        return Err(broken(Fault::Argument));
    }
    let count = usize::from(tiff.short(first).ok_or(Profiles::Unmeasured)?);
    let end = first.saturating_add(2).saturating_add(count.saturating_mul(12));
    if end > data.len() {
        return Err(broken(Fault::Pixels));
    }
    tiff.long(end).ok_or(broken(Fault::Short))?;
    let exif = tiff.entry(first, EXIF, LONG).and_then(|entry| tiff.size(entry.saturating_add(8)));
    Ok(exif.filter(|&at| at != 0).and_then(|at| space(tiff, at)))
}

#[cfg(test)]
mod tests;
