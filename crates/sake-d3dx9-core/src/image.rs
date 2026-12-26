//! 画像ファイルの見出しから D3DXIMAGE_INFO を作る。
//!
//! d3dx9_35 は入れ物ごとに自前の読み方をし、画素を読まずに済む形式 (PNG・TGA・基準の JPEG) と、全部の画素があるかまで見る形式 (BMP・DDS・PFM・
//! HDR) がある。受ける形式と長さの境目は guest/d3dximage.golden で測った。

mod bmp;
mod dds;
mod jpeg;
mod plain;
mod png;
#[cfg(test)]
mod tests;

/// D3DFORMAT のうち、画像の答えに現れるもの。
pub(crate) mod format {
    pub const R8G8B8: u32 = 20;
    pub const A8R8G8B8: u32 = 21;
    pub const X8R8G8B8: u32 = 22;
    pub const R5G6B5: u32 = 23;
    pub const X1R5G5B5: u32 = 24;
    pub const A1R5G5B5: u32 = 25;
    pub const A4R4G4B4: u32 = 26;
    pub const R3G3B2: u32 = 27;
    pub const A8: u32 = 28;
    pub const A8R3G3B2: u32 = 29;
    pub const X4R4G4B4: u32 = 30;
    pub const A2B10G10R10: u32 = 31;
    pub const A8B8G8R8: u32 = 32;
    pub const X8B8G8R8: u32 = 33;
    pub const G16R16: u32 = 34;
    pub const A2R10G10B10: u32 = 35;
    pub const A16B16G16R16: u32 = 36;
    pub const P8: u32 = 41;
    pub const L8: u32 = 50;
    pub const A8L8: u32 = 51;
    pub const A4L4: u32 = 52;
    pub const V8U8: u32 = 60;
    pub const L6V5U5: u32 = 61;
    pub const X8L8V8U8: u32 = 62;
    pub const Q8W8V8U8: u32 = 63;
    pub const V16U16: u32 = 64;
    pub const L16: u32 = 81;
    pub const Q16W16V16U16: u32 = 110;
    pub const R16F: u32 = 111;
    pub const G16R16F: u32 = 112;
    pub const A16B16G16R16F: u32 = 113;
    pub const R32F: u32 = 114;
    pub const G32R32F: u32 = 115;
    pub const A32B32G32R32F: u32 = 116;
    pub const CXV8U8: u32 = 117;
}

/// D3DXIMAGE_FILEFORMAT。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileFormat {
    /// BMP。
    Bmp,
    /// JPEG。
    Jpg,
    /// TGA。
    Tga,
    /// PNG。
    Png,
    /// DDS。
    Dds,
    /// PPM。
    Ppm,
    /// 見出し (BITMAPFILEHEADER) の無い BMP。
    Dib,
    /// Radiance HDR。
    Hdr,
    /// PFM。
    Pfm,
}

/// 資源の種類 (D3DRESOURCETYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    /// 平面のテクスチャ。
    Texture,
    /// 立体。
    Volume,
    /// キューブ。
    Cube,
}

impl FileFormat {
    /// D3DXIMAGE_FILEFORMAT の値。
    ///
    /// # 契約
    /// - 後: d3dx9 の列挙の値 @test(a_flat_picture_has_one_level) @test(sake::guests d3dximage::the_default_host_matches_windows)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            FileFormat::Bmp => 0,
            FileFormat::Jpg => 1,
            FileFormat::Tga => 2,
            FileFormat::Png => 3,
            FileFormat::Dds => 4,
            FileFormat::Ppm => 5,
            FileFormat::Dib => 6,
            FileFormat::Hdr => 7,
            FileFormat::Pfm => 8,
        }
    }
}

impl Resource {
    /// D3DRESOURCETYPE の値。
    ///
    /// # 契約
    /// - 後: d3d9 の列挙の値 @test(a_flat_picture_has_one_level) @test(sake::guests d3dximage::the_default_host_matches_windows)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Resource::Texture => 3,
            Resource::Volume => 4,
            Resource::Cube => 5,
        }
    }
}

/// D3DXIMAGE_INFO。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 奥行き。
    pub depth: u32,
    /// 段の数。
    pub mips: u32,
    /// D3DFORMAT。
    pub format: u32,
    /// 資源の種類。
    pub resource: Resource,
    /// ファイルの形式。
    pub file: FileFormat,
}

impl Info {
    /// 一段の平面の画像。
    ///
    /// # 契約
    /// - 後: 奥行きと段が 1 のテクスチャ @test(a_flat_picture_has_one_level)
    ///
    /// 篩型で絞らない: どの値でも
    const fn flat(width: u32, height: u32, format: u32, file: FileFormat) -> Info {
        Info { width, height, depth: 1, mips: 1, format, resource: Resource::Texture, file }
    }

    /// 形式の指定が無いテクスチャに頼む元の形式。`chained` は段が二つ以上。
    ///
    /// # 契約
    /// - 後: 段を続ける BMP と DIB のパレットの画像は、索引の下の段を作れないので X8R8G8B8。他は画像の形式 @test(only_chained_paletted_bitmaps_lose_their_palette) @test(sake::guests d3dxtexres::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも (選ぶだけ)
    #[must_use]
    pub const fn loaded_format(self, chained: bool) -> u32 {
        if chained && self.format == format::P8 && matches!(self.file, FileFormat::Bmp | FileFormat::Dib) { format::X8R8G8B8 } else { self.format }
    }

    /// D3DXIMAGE_INFO の 7 語。
    ///
    /// # 契約
    /// - 後: 構造体の並びの順 @test(sake::guests d3dximage::the_default_host_matches_windows)
    #[must_use]
    pub const fn words(self) -> [u32; 7] {
        [self.width, self.height, self.depth, self.mips, self.format, self.resource.code(), self.file.code()]
    }
}

/// `data` の `at` からの `N` バイト。
///
/// 篩型で絞らない: どの番目でも (外なら `None`)
fn array<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..)?.first_chunk().copied()
}

/// 画像の情報。d3dx が読めない中身は `None` (D3DXERR_INVALIDDATA)。
///
/// # 契約
/// - 後: 名乗りで形式を選び、どれでもなければ見出しの無い BMP、TGA の順に試す @test(sake::guests d3dximage::the_default_host_matches_windows) @test(no_bytes_make_it_panic)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
#[must_use]
pub fn info(data: &[u8]) -> Option<Info> {
    match data {
        [b'B', b'M', ..] => bmp::file(data),
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => png::read(data),
        [0xFF, 0xD8, ..] => jpeg::read(data),
        [b'D', b'D', b'S', b' ', ..] => dds::read(data),
        [b'P', b'3' | b'6', ..] => plain::ppm(data),
        [b'P', b'F' | b'f', b'\n', ..] => plain::pfm(data),
        [b'#', b'?', b'R', b'A', b'D', b'I', b'A', b'N', b'C', b'E', b'\n', ..] => plain::hdr(data),
        _ => bmp::bare(data).or_else(|| plain::tga(data)),
    }
}
