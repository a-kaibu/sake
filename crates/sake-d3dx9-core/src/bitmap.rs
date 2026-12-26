//! ファイルからのテクスチャに読む BMP の画素と、大きさの決め方。
//!
//! 読むのは BITMAPINFOHEADER の 24・32 bit の非圧縮で下の行から並ぶ物 (guest/d3dxtexfile.golden で測った物)。

use crate::dxt::Codec;
use crate::image::{FileFormat, Info};
use crate::load::Format;

mod indexed;
mod dds;
mod jpeg;
mod png;
mod tga;

pub use dds::{MipFilter, below};
pub use indexed::Indexed;
mod part;
pub use part::Part;
#[cfg(test)]
mod tests;

/// BITMAPFILEHEADER と BITMAPINFOHEADER を足した大きさ。
const HEADERS: usize = 54;
/// BITMAPINFOHEADER の大きさ。
const DIB_HEADER: usize = 40;

/// 読んだ画素。上の行から並び、行の間は詰める。
#[derive(Debug, PartialEq, Eq)]
pub struct Bitmap {
    /// 画素の形式 (8 ビットは L8・A8L8・X8R8G8B8・A8R8G8B8、16 ビットは L16・A16B16G16R16)。
    pub format: Format,
    /// 画素。
    pub bytes: Vec<u8>,
    /// パレットの画像の索引とパレット。`bytes` はそのパレットで引いた色。
    pub indexed: Option<Indexed>,
    /// `bytes` が塊の並びならその形式 (このとき `format` は展開した色の形式)。
    pub blocks: Option<Codec>,
}

/// 画素を読めない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// 中身が壊れている (D3DXERR_INVALIDDATA)。
    Broken,
    /// 扱う形でない。
    Unmeasured,
}

/// `info` の読んだ `data` の画素。
///
/// # 契約
/// - 拒む: 画素ごとに並ぶ扱う形式の DDS と、BITMAPINFOHEADER の 8・24・32 bit の非圧縮で下の行から並ぶ BMP と DIB と、深さ 8・16 の PNG と深さ 4・8 のパレットの PNG と、三色か灰色の JPEG と TGA でなければ `Unmeasured` @test(only_plain_bottom_up_bitmaps_are_read)
/// - 後: 画素の流れが壊れた PNG は `Broken` @test(sake::guests d3dxtexpng::the_default_host_matches_windows)
/// - 後: 上の行から並ぶ A8R8G8B8 (24 bit は X8R8G8B8 でアルファの桁は 0) @test(rows_come_out_top_down)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub fn decode(data: &[u8], info: Info) -> Result<Bitmap, Unread> {
    match info.file {
        FileFormat::Bmp | FileFormat::Dib => windows_bitmap(data, info).ok_or(Unread::Unmeasured),
        FileFormat::Png => png::decode(data),
        FileFormat::Jpg => jpeg::decode(data),
        FileFormat::Tga => tga::decode(data),
        FileFormat::Dds => dds::level(data, info, 0),
        FileFormat::Ppm | FileFormat::Hdr | FileFormat::Pfm => Err(Unread::Unmeasured),
    }
}

/// 画素まで読んで分かる画像の情報: TGA は、透明度の桁の無い 16 ビットの形式を画素で決める。
///
/// # 契約
/// - 後: TGA の画素が X1R5G5B5 なら形式は X1R5G5B5、他は `info` のまま @test(a_tga_without_alpha_bits_is_shown_as_x1r5g5b5)
///
/// 篩型で絞らない: どの値でも (形式を選ぶだけ)
#[must_use]
pub fn loaded_info(info: Info, picture: &Bitmap) -> Info {
    if info.file == FileFormat::Tga && picture.format == Format::X1R5G5B5 { Info { format: picture.format.code(), ..info } } else { info }
}

/// `info` の読んだ `data` の上から `level` 段目の画素。DDS でない画像はどの段も同じ一枚。
///
/// # 契約
/// - 拒む: [`decode`] と同じ。DDS の無い段は `Broken` @test(only_dds_has_lower_levels)
/// - 後: DDS はファイルのその段 @test(sake::guests d3dxtexdds::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub fn decode_level(data: &[u8], info: Info, level: u32) -> Result<Bitmap, Unread> {
    if info.file == FileFormat::Dds { dds::level(data, info, level) } else { decode(data, info) }
}

/// 索引の画像の色の数の最大 (8 ビット)。
const COLORS: u32 = 256;

/// BMP と、見出し (BITMAPFILEHEADER) の無い DIB の画素。
///
/// 8 ビットはパレットを引いた X8R8G8B8 (X の桁は 0) で、索引と、透明度を全て不透明にしたパレットを持つ (guest/d3dxtexres.golden)。
fn windows_bitmap(data: &[u8], info: Info) -> Option<Bitmap> {
    let base = if info.file == FileFormat::Dib { 0 } else { HEADERS.checked_sub(DIB_HEADER)? };
    let header = data.get(base..)?;
    let word = |at: usize| Some(u32::from_le_bytes(*header.get(at..)?.first_chunk()?));
    if word(0)? != 40 || word(16)? != 0 || word(8)?.cast_signed() <= 0 {
        return None;
    }
    let bits = u16::from_le_bytes(*header.get(14..)?.first_chunk()?);
    let (step, colors) = match bits {
        8 => (1usize, match word(32)? {
            0 => COLORS,
            used @ 1..=COLORS => used,
            _ => return None,
        }),
        24 => (3, 0),
        32 => (4, 0),
        _ => return None,
    };
    let width = usize::try_from(info.width).ok()?;
    let height = usize::try_from(info.height).ok()?;
    let row = width.checked_mul(step)?;
    let stride = row.checked_add(3)? & !3;
    let entries = usize::try_from(colors).ok()?.checked_mul(4)?;
    let after = base.checked_add(DIB_HEADER)?.checked_add(entries)?;
    // BMP の画素の始まりは bfOffBits が指すが、見出しとパレットより前にはしない。
    let start = if info.file == FileFormat::Dib { after } else { usize::try_from(u32::from_le_bytes(*data.get(10..)?.first_chunk()?)).ok()?.max(after) };
    let mut rows = Vec::new();
    for y in (0..height).rev() {
        let from = start.checked_add(stride.checked_mul(y)?)?;
        rows.extend_from_slice(data.get(from..from.checked_add(row)?)?);
    }
    if step == 1 {
        let palette = header.get(DIB_HEADER..DIB_HEADER.checked_add(entries)?)?;
        return Some(paletted(palette, rows));
    }
    // 32 ビットは、透明度が全て 0 なら X8R8G8B8 として読む (読んだ情報の形式と同じ)。
    let format = if step == 3 || info.format == Format::X8R8G8B8.code() { Format::X8R8G8B8 } else { Format::A8R8G8B8 };
    let mut bytes = Vec::new();
    for pixel in rows.chunks_exact(step) {
        bytes.extend_from_slice(pixel);
        if step == 3 {
            bytes.push(0);
        }
    }
    Some(Bitmap { format, bytes, indexed: None, blocks: None })
}

/// B・G・R・予備の 4 バイトの色の並び `palette` を、索引 `indices` で引いた画素。
fn paletted(palette: &[u8], indices: Vec<u8>) -> Bitmap {
    let colors: Vec<u32> = palette.as_chunks::<4>().0.iter().map(|&[blue, green, red, _]| u32::from_le_bytes([blue, green, red, u8::MAX])).collect();
    let indexed = Indexed::new(&colors, indices);
    let bytes = indexed.expanded().as_chunks::<4>().0.iter().flat_map(|&[blue, green, red, _]| [blue, green, red, 0]).collect();
    Bitmap { format: Format::X8R8G8B8, bytes, indexed: Some(indexed), blocks: None }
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
