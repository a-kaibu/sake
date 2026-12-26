//! JPEG の画素。三色は X8R8G8B8、灰色は L8 にする (guest/d3dxtexjpeg.golden で測った物)。
//!
//! 画素の解読は [`sake_image`] に任せる。d3dx は、終わりの印まで届かない物と四色の物を壊れた中身として断る。

use sake_image::{File, Format as Pixel};

use super::{Bitmap, Unread};
use crate::load::Format;

/// 画像の終わりの印。
const END: u8 = 0xD9;
/// 走査の始まりの印。
const SCAN: u8 = 0xDA;

/// 長さを持たない印 (詰め物の 0、再開の印、TEM)。
const fn bare(marker: u8) -> bool {
    matches!(marker, 0x00 | 0x01 | 0xD0..=0xD8)
}

/// 印を順にたどって、走査の後の終わりの印まで届くか。
///
/// # 契約
/// - 後: 長さのある塊の中と、走査の詰め物の後の 0 は印と読まない @test(a_file_ends_at_its_end_marker)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (届かなければ偽)
fn ended(data: &[u8]) -> bool {
    let mut rest = data.get(2..);
    let mut scanned = false;
    while let Some(bytes) = rest {
        let Some(at) = bytes.iter().position(|&byte| byte == 0xFF) else { return false };
        let Some((&[_, marker], after)) = bytes.get(at..).and_then(<[u8]>::split_first_chunk::<2>) else { return false };
        if marker == END {
            return scanned;
        }
        if marker == 0xFF {
            rest = bytes.get(at..).and_then(|bytes| bytes.get(1..));
        } else if bare(marker) {
            rest = Some(after);
        } else {
            scanned |= marker == SCAN;
            let Some(&length) = after.first_chunk::<2>() else { return false };
            rest = after.get(usize::from(u16::from_be_bytes(length))..);
        }
    }
    false
}

/// `data` の画素。
///
/// # 契約
/// - 拒む: 終わりの印まで届かないか、四色なら `Broken`。読めない作りは `Unmeasured` @test(a_file_ends_at_its_end_marker) @test(sake::guests d3dxtexjpeg::the_default_host_matches_windows)
/// - 後: 三色は X8R8G8B8 で X の桁は 0、灰色は L8 @test(sake::guests d3dxtexjpeg::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn decode(data: &[u8]) -> Result<Bitmap, Unread> {
    if !ended(data) {
        return Err(Unread::Broken);
    }
    let file = File::read(data).map_err(|_| Unread::Unmeasured)?;
    let picture = file.pictures.first().ok_or(Unread::Unmeasured)?;
    let format = match picture.format {
        Pixel::Gray8 => Format::L8,
        Pixel::Bgr24 => Format::X8R8G8B8,
        Pixel::Cmyk32 => return Err(Unread::Broken),
        Pixel::BlackWhite
        | Pixel::Gray2
        | Pixel::Gray4
        | Pixel::Gray16
        | Pixel::Bgr555
        | Pixel::Bgr565
        | Pixel::Rgb24
        | Pixel::Bgr32
        | Pixel::Bgra32
        | Pixel::Pbgra32
        | Pixel::Rgb32
        | Pixel::Rgba32
        | Pixel::Prgba32
        | Pixel::Rgb48
        | Pixel::Rgba64
        | Pixel::Alpha8
        | Pixel::Index(_) => return Err(Unread::Unmeasured),
    };
    let rows = picture.pixels.as_ref().map_err(|_| Unread::Unmeasured)?;
    let width = usize::try_from(picture.size.width).map_err(|_| Unread::Unmeasured)?;
    let mut bytes = Vec::new();
    for y in 0..picture.size.height {
        if format == Format::L8 {
            bytes.extend(rows.row(y).iter().take(width));
        } else {
            for &[blue, green, red] in rows.row(y).as_chunks::<3>().0.iter().take(width) {
                bytes.extend_from_slice(&[blue, green, red, 0]);
            }
        }
    }
    Ok(Bitmap { format, bytes, indexed: None, blocks: None })
}

#[cfg(test)]
mod tests;
