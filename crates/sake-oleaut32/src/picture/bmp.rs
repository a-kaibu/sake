//! BMP のファイルの読み方 (OleLoadPicture の絵)。
//!
//! Windows 実機 (guest/olebmp.golden) で測った。
//! - 24 ビットと 32 ビットの BI_RGB の BMP は、同じビットの数の下から上の DIB のビットマップになる。上から下の BMP も下から上へ
//!   並べ直す。
//! - ファイルの見出しの大きさの欄が塊より小さくても、画素が収まっていれば読める。画素の後の余りは読まない。
//! - 行の終わりの詰め物は 0 になる。
//! - 解像度と画素の大きさ (biSizeImage) の欄は絵を変えない。

use super::{Dib, bottom_up};
use crate::cases::Oleaut32Case;
use sake_gdi32::packed::{Coding, Header, header_of};
use sake_gdi32::surface::{Depth, Layout};
use sake::win::geom::{Size, Span};
use sake::win::pixels::read_le;

/// ファイルの初めの "BM"。
pub(super) const MAGIC: [u8; 2] = *b"BM";
/// BITMAPFILEHEADER の大きさ。
const FILE_HEADER: usize = 14;

/// BMP のファイル `file` の絵。
///
/// # 契約
/// - 拒む: [`header_of`] の読まない見出し、24 ビットと 32 ビットの BI_RGB でない画素、見出しのすぐ後でない画素、画素の終わりに届かないファイルか大きさの欄なら `BmpShape`
/// - 後: 下から上の、同じビットの数の画素 @test(sake::guests olebmp::the_default_host_matches_windows) @test(only_the_measured_shape_is_read)
///
/// 篩型で絞らない: 切れ端はどの長さでも (届かなければ拒む)
pub(super) fn decode(file: &[u8]) -> Result<Dib, Oleaut32Case> {
    read(file).ok_or(Oleaut32Case::BmpShape)
}

/// [`decode`] の、理由の無い形。
///
/// # 契約
/// - 拒む: [`decode`] の拒むものなら `None`
/// - 後: [`decode`] の絵 @test(only_the_measured_shape_is_read)
///
/// 篩型で絞らない: 切れ端はどの長さでも (届かなければ拒む)
fn read(file: &[u8]) -> Option<Dib> {
    let packed = file.strip_prefix(&MAGIC).and_then(|_| file.get(FILE_HEADER..))?;
    let (top_down, found) = match header_of(packed) {
        Header::Layout(found) => (false, found),
        Header::TopDown(found) => (true, found),
        Header::Unmeasured(_) => return None,
    };
    let depth = match found.coding {
        Coding::Rgb24 => Depth::Rgb24,
        Coding::Rgb32 => Depth::Rgb32,
        Coding::Indexed(_) | Coding::Rle8 | Coding::Rle4 | Coding::Fields16(_) | Coding::Fields32(_) => return None,
    };
    let start = usize::try_from(found.bits_at).ok()?.checked_add(FILE_HEADER)?;
    let end = start.checked_add(usize::try_from(found.bits_len).ok()?)?;
    let [size, offset] = [read_le(file, Span { start: 2, len: 4 })?, read_le(file, Span { start: 10, len: 4 })?];
    if usize::try_from(offset) != Ok(start) || usize::try_from(size).ok()? < end {
        return None;
    }
    let bits = file.get(start..end)?;
    let layout = Layout::new(Size { width: i32::try_from(found.width).ok()?, height: i32::try_from(found.height).ok()? }, depth)?;
    let stride = usize::try_from(layout.stride()).ok()?;
    let mut pixels = if top_down { bottom_up(layout, stride, bits)? } else { bits.to_vec() };
    // 行の終わりの詰め物は、ファイルの値によらず 0 になる。
    let used = usize::try_from(found.width).ok()?.checked_mul(if depth == Depth::Rgb24 { 3 } else { 4 })?;
    for row in pixels.chunks_exact_mut(stride) {
        row.get_mut(used..)?.fill(0);
    }
    Some(Dib { layout, pixels })
}

#[cfg(test)]
mod tests {
    use super::{Dib, read};
    use sake::win::geom::Size;
    use sake_gdi32::surface::{Depth, Layout};

    /// 2x2 の 24 ビットの BMP。画素のバイトは 1 から 16。
    fn file(height: i32) -> Vec<u8> {
        let mut file = b"BM".to_vec();
        for word in [70u32, 0, 54, 40, 2, height.cast_unsigned(), 0x0018_0001, 0, 0, 0, 0, 0, 0] {
            file.extend(word.to_le_bytes());
        }
        file.extend(1..=16);
        file
    }

    #[test]
    fn only_the_measured_shape_is_read() {
        let layout = Layout::new(Size { width: 2, height: 2 }, Depth::Rgb24).expect("並び");
        let (bottom, top) = ([1, 2, 3, 4, 5, 6, 0, 0], [9, 10, 11, 12, 13, 14, 0, 0]);
        assert_eq!(read(&file(2)), Some(Dib { layout, pixels: [bottom, top].concat() }));
        // 上から下の行は並べ直す。
        assert_eq!(read(&file(-2)), Some(Dib { layout, pixels: [top, bottom].concat() }));
        assert_eq!(read(file(2).get(..69).expect("短いファイル")), None);
        // (壊す位置, 値): 印、大きさの欄、画素の位置、見出しの大きさ、ビットの数、圧縮。
        for (at, value) in [(0, b'X'), (2, 69), (10, 55), (14, 41), (28, 16), (30, 3)] {
            let mut broken = file(2);
            *broken.get_mut(at).expect("見出しの中") = value;
            assert_eq!(read(&broken), None, "{at}");
        }
        // 余りのバイトと、解像度の欄は読まない。
        let mut longer = file(2);
        longer.push(0xEE);
        *longer.get_mut(38).expect("見出しの中") = 0x12;
        assert_eq!(read(&longer), read(&file(2)));
    }
}
