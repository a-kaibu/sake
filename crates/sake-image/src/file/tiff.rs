//! TIFF。ページの目録 (IFD) を順にたどり、帯に分けた画素を絵にする。測った形だけを読み、ほかは `Unmeasured`。
//! 測った規則は docs/measured/windowscodecs.md。

mod ifd;
mod packed;
mod pieces;
mod pixels;
#[cfg(test)]
mod tests;

use super::{Picture, Unread};

/// TIFF の名乗りで始まるか。
///
/// # 契約
/// - 後: 小さい桁か大きい桁の順の印と 42 で始まれば真 @test(only_tiffs_are_read_as_tiffs)
pub(super) fn named(data: &[u8]) -> bool {
    data.starts_with(b"II*\0") || data.starts_with(b"MM\0*")
}

/// ページの順の絵。
///
/// # 契約
/// - 拒む: 目録が読めないか、測っていない作りのページがあれば `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: ページごとに一つの絵 @test(tiff_pages_are_decoded)
pub(super) fn read(data: &[u8]) -> Result<Vec<Picture>, Unread> {
    ifd::pages(data)?.iter().map(|page| pixels::picture(data, page)).collect()
}
