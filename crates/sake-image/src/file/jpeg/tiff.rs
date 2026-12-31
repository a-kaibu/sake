//! Exif の TIFF の塊の読み方と、色の空間の項目の有り無し。
//!
//! 全て Windows 実機 (guest/wicctx.golden) で測った。

use crate::file::{Fault, Profiles};

pub(super) const SHORT: u16 = 3;
pub(super) const LONG: u16 = 4;
const EXIF: u16 = 0x8769;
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

/// 位置 `ifd` の IFD の、番号 `tag` の項目があるか。
fn holds(tiff: Tiff<'_>, ifd: usize, tag: u16) -> bool {
    let Some(count) = tiff.short(ifd) else { return false };
    (0..usize::from(count)).any(|index| tiff.short(ifd.saturating_add(2).saturating_add(index.saturating_mul(12))) == Some(tag))
}

/// `Exif` の後の TIFF の塊の、Exif の IFD に色の空間の項目があるか。
///
/// # Errors
///
/// 読めない塊への Windows の答え ([`Profiles::Broken`])、測っていない作りは [`Profiles::Unmeasured`]。
///
/// # 契約
/// - 後: 初めの IFD までが読めれば、Exif の IFD を指す LONG の項目の先に色の空間の番号があるか @test(sake::guests wicctx::the_default_host_matches_windows) @test(broken_blocks_answer)
pub fn color_space(data: &[u8]) -> Result<bool, Profiles> {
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
    Ok(exif.is_some_and(|at| at != 0 && holds(tiff, at, COLOR_SPACE)))
}

#[cfg(test)]
mod tests;
