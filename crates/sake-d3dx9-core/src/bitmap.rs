//! ファイルからのテクスチャに読む BMP の画素と、大きさの決め方。
//!
//! 読むのは BITMAPINFOHEADER の 24・32 bit の非圧縮で下の行から並ぶ物 (guest/d3dxtexfile.golden で測った物)。

use crate::image::{FileFormat, Info};
use crate::load::Format;

#[cfg(test)]
mod tests;

/// BITMAPFILEHEADER と BITMAPINFOHEADER を足した大きさ。
const HEADERS: usize = 54;

/// 読んだ画素。上の行から並び、行の間は詰める。
#[derive(Debug, PartialEq, Eq)]
pub struct Bitmap {
    /// 画素の形式 (A8R8G8B8 か X8R8G8B8)。
    pub format: Format,
    /// 画素。
    pub bytes: Vec<u8>,
}

/// `info` の読んだ `data` の画素。扱う形でないか、足りなければ `None`。
///
/// # 契約
/// - 拒む: BITMAPINFOHEADER の 24・32 bit の非圧縮で下の行から並ぶ BMP でなければ `None` @test(only_plain_bottom_up_bitmaps_are_read)
/// - 後: 上の行から並ぶ A8R8G8B8 (24 bit は X8R8G8B8 でアルファの桁は 0) @test(rows_come_out_top_down)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[must_use]
pub fn decode(data: &[u8], info: Info) -> Option<Bitmap> {
    let word = |at: usize| Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?));
    if info.file != FileFormat::Bmp || word(14)? != 40 || word(30)? != 0 || word(22)?.cast_signed() <= 0 {
        return None;
    }
    let bits = u16::from_le_bytes(*data.get(28..)?.first_chunk()?);
    let (format, step) = match bits {
        24 => (Format::X8R8G8B8, 3usize),
        32 => (Format::A8R8G8B8, 4usize),
        _ => return None,
    };
    let width = usize::try_from(info.width).ok()?;
    let height = usize::try_from(info.height).ok()?;
    let row = width.checked_mul(step)?;
    let stride = row.checked_add(3)? & !3;
    let start = usize::try_from(word(10)?).ok()?.max(HEADERS);
    let mut bytes = Vec::new();
    for y in (0..height).rev() {
        let from = start.checked_add(stride.checked_mul(y)?)?;
        for pixel in data.get(from..from.checked_add(row)?)?.chunks_exact(step) {
            bytes.extend_from_slice(pixel);
            if step == 3 {
                bytes.push(0);
            }
        }
    }
    Some(Bitmap { format, bytes })
}

/// `side` 以上の最も小さい 2 の冪。2^31 を超えれば `None`。
///
/// # 契約
/// - 後: 上の通り (0 は 1) @test(powers_of_two_round_up)
///
/// 篩型で絞らない: どの値でも (超えれば `None`)
#[must_use]
pub const fn power_of_two(side: u32) -> Option<u32> {
    side.checked_next_power_of_two()
}
