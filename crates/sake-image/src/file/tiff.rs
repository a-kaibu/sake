//! TIFF。ページの目録 (IFD) を順にたどり、帯に分けた画素を絵にする。測った形だけを読み、ほかは `Unmeasured`。
//! 測った規則は docs/measured/windowscodecs.md。

mod ifd;
mod packed;
mod pieces;
mod pixels;
mod widen;
#[cfg(test)]
mod tests;

use super::{Color, Picture, Profiles, Unread, jpeg};

/// TIFF の名乗りで始まるか。
///
/// # 契約
/// - 後: 小さい桁か大きい桁の順の印と 42 で始まれば真 @test(only_tiffs_are_read_as_tiffs)
pub(super) fn named(data: &[u8]) -> bool {
    data.starts_with(b"II*\0") || data.starts_with(b"MM\0*")
}

/// ページの順の絵と、各ページの持つ色の数。
///
/// # 契約
/// - 拒む: 目録が読めないか、測っていない作りのページがあれば `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: ページごとに一つの絵と数 @test(tiff_pages_are_decoded) @test(tiff_pages_list_their_colors)
pub(super) fn read(data: &[u8]) -> Result<(Vec<Picture>, Vec<Profiles>), Unread> {
    let pages = ifd::pages(data)?;
    let pictures = pages.iter().map(|page| pixels::picture(data, page)).collect::<Result<_, _>>()?;
    let profiles = pages.iter().map(|page| Profiles::Listed(jpeg::page_colors(data, page.at).iter().fold(0_u32, |count, _| count.saturating_add(1)))).collect();
    Ok((pictures, profiles))
}

/// `frame` 番目のページの持つ色。読まないファイルと、無いページは空。
///
/// # 契約
/// - 後: 数は [`read`] の数 @test(tiff_pages_list_their_colors)
pub(super) fn colors(data: &[u8], frame: u32) -> Vec<Color> {
    let page = match (ifd::pages(data), usize::try_from(frame)) {
        (Ok(pages), Ok(at)) => pages.get(at).map(|page| page.at),
        (Err(_), _) | (_, Err(_)) => None,
    };
    match page {
        Some(at) => jpeg::page_colors(data, at),
        None => Vec::new(),
    }
}
