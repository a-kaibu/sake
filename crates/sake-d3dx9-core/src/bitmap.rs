//! ファイルからのテクスチャに読む BMP の画素と、大きさの決め方。
//!
//! BMP の画素は [`windows`] が読む。

use crate::dxt::Codec;
use crate::image::{FileFormat, Info};
use crate::load::Format;

mod indexed;
mod dds;
mod jpeg;
mod packed;
mod png;
mod rle;
mod tga;
mod windows;

pub use dds::{MipFilter, Place, below};
pub use indexed::Indexed;
mod part;
pub use part::Part;
#[cfg(test)]
mod tests;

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
/// - 拒む: 画素ごとに並ぶ扱う形式の DDS と、見出しが 12・40・108・124 バイトの BMP と DIB と、PNG と、三色か灰色の JPEG と TGA でなければ `Unmeasured` @test(unmeasured_bitmaps_are_refused)
/// - 後: 画素の流れが壊れた PNG は `Broken` @test(sake::guests d3dxtexpng::the_default_host_matches_windows)
/// - 後: 上の行から並ぶ A8R8G8B8 (24 bit は X8R8G8B8 でアルファの桁は 0) @test(rows_come_out_top_down)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub fn decode(data: &[u8], info: Info) -> Result<Bitmap, Unread> {
    match info.file {
        FileFormat::Bmp | FileFormat::Dib => windows::decode(data, info).ok_or(Unread::Unmeasured),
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

/// `info` の読んだ `data` の面と段 `at` の画素。立体は奥行きの面を順に詰める。DDS でない画像はどの面も段も同じ一枚。
///
/// # 契約
/// - 拒む: [`decode`] と同じ。DDS の無い面と段は `Broken` @test(faces_follow_each_other)
/// - 後: DDS はファイルのその面と段 @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub fn decode_place(data: &[u8], info: Info, at: Place) -> Result<Bitmap, Unread> {
    if info.file == FileFormat::Dds { dds::place(data, info, at) } else { decode(data, info) }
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
