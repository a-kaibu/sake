//! IDirect3D・2・3 の EnumDevices と FindDevice が挙げる装置 (guest/d3d6lists.golden)。

use sake_num::{Absent, OrAbsent as _};
use crate::caps::{WORDS, hardware, record_of, software};
use crate::devices::{DEVICES, Edition, Named, Rasterizer};

/// 列挙を聞いた IDirect3D の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Root {
    /// IDirect3D。
    First,
    /// IDirect3D2。
    Second,
    /// IDirect3D3。
    Third,
}

impl Root {
    /// EnumDevices が挙げる装置。挙げる順。
    #[must_use]
    pub const fn listed(self) -> &'static [Rasterizer] {
        match self {
            Self::First => &[Rasterizer::Ramp, Rasterizer::Rgb, Rasterizer::Hal],
            Self::Second => &[Rasterizer::Ramp, Rasterizer::Rgb, Rasterizer::Hal, Rasterizer::Mmx],
            Self::Third => &[Rasterizer::Rgb, Rasterizer::Hal],
        }
    }

    /// FindDevice が GUID `wanted` で見つける装置。挙げる装置のうち MMX は見つからない。
    #[must_use]
    pub fn find(self, wanted: &[u8]) -> Option<Rasterizer> {
        self.listed().iter().find(|&&rasterizer| rasterizer != Rasterizer::Mmx && guid_of(rasterizer) == wanted).copied()
    }

    /// 能力の記述の語の数。
    const fn words(self) -> usize {
        match self {
            Self::First => 43,
            Self::Second => 51,
            Self::Third => WORDS,
        }
    }

    /// 装置 `rasterizer` のハードウェアとソフトウェアの能力の記述 (D3DDEVICEDESC)。
    #[must_use]
    pub fn records(self, rasterizer: Rasterizer) -> [Vec<u8>; 2] {
        let edition = match self {
            Self::First | Self::Second => Edition::Second,
            Self::Third => Edition::Third,
        };
        [record_of(hardware(rasterizer), self.words()), record_of(software(rasterizer, edition), self.words())]
    }
}

/// Direct3D 5 の装置が挙げるテクスチャの形式の数。
const EARLY_FORMATS: usize = 6;

/// Direct3D 7 の HAL の装置の EnumTextureFormats が挙げる画素の形式 (DDPIXELFORMAT の 8 語) を、挙げる順に (guest/ddzdxt.golden、CI の Windows)。
pub const HAL_TEXTURE_FORMATS: [[u32; 8]; 19] = [
    [32, 0x40, 0, 0x20, 0x00ff_0000, 0xff00, 0xff, 0],
    [32, 0x40, 0, 0x10, 0xf800, 0x7e0, 0x1f, 0],
    [32, 0x41, 0, 0x20, 0x00ff_0000, 0xff00, 0xff, 0xff00_0000],
    [32, 0x4, 0x20, 0, 0, 0, 0, 0],
    [32, 0x41, 0, 0x10, 0x7c00, 0x3e0, 0x1f, 0x8000],
    [32, 0x40, 0, 0x10, 0x7c00, 0x3e0, 0x1f, 0],
    [32, 0x41, 0, 0x10, 0xf00, 0xf0, 0xf, 0xf000],
    [32, 0x40, 0, 0x10, 0xf00, 0xf0, 0xf, 0],
    [32, 0x0008_0000, 0, 0x10, 0xff, 0xff00, 0, 0],
    [32, 0x0002_0000, 0, 0x8, 0xff, 0, 0, 0],
    [32, 0x2, 0, 0x8, 0, 0, 0, 0],
    [32, 0x0002_0001, 0, 0x10, 0xff, 0, 0, 0xff00],
    [32, 0x4, 0x3154_5844, 0, 0, 0, 0, 0],
    [32, 0x4, 0x3254_5844, 0, 0, 0, 0, 0],
    [32, 0x4, 0x3354_5844, 0, 0, 0, 0, 0],
    [32, 0x4, 0x3454_5844, 0, 0, 0, 0, 0],
    [32, 0x4, 0x3554_5844, 0, 0, 0, 0, 0],
    [32, 0x60, 0, 0x8, 0, 0, 0, 0],
    [32, 0x61, 0, 0x10, 0, 0, 0, 0xff00],
];

/// Direct3D 5 と 6 の装置の EnumTextureFormats が呼び返しへ渡すもの。`formats` は画素の形式 (DDPIXELFORMAT) で、挙げる順。
///
/// 6 の装置は画素の形式のまま、5 の装置は先頭の 6 つを、テクスチャの面の記述 (DDSURFACEDESC) に入れて渡す。
#[must_use]
pub fn texture_formats(edition: Edition, formats: &[[u8; 32]]) -> Vec<Vec<u8>> {
    match edition {
        Edition::Third => formats.iter().map(|format| format.to_vec()).collect(),
        Edition::First { .. } | Edition::Second => formats.iter().take(EARLY_FORMATS).map(description).collect(),
    }
}

/// 画素の形式 `format` のテクスチャの DDSURFACEDESC (108 バイト): 旗は CAPS と PIXELFORMAT、性質は TEXTURE。
fn description(format: &[u8; 32]) -> Vec<u8> {
    let mut words = [0_u32; 27];
    let [size, flags, .., pixels_and_caps] = &mut words;
    *size = 108;
    *flags = 0x1001;
    *pixels_and_caps = 0x1000;
    let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    if let Some(place) = bytes.get_mut(72..104) {
        place.copy_from_slice(format);
    }
    bytes
}

/// 装置の GUID の 16 バイト。
#[must_use]
pub fn guid_of(rasterizer: Rasterizer) -> &'static [u8] {
    DEVICES.iter().find(|(_, named)| *named == Named::Drawing(rasterizer)).map(|(guid, _)| guid.as_slice()).absent(Absent::NotFound, &[])
}

/// 装置の説明と名前 (NUL 終わり)。
#[must_use]
pub const fn described(rasterizer: Rasterizer) -> [&'static [u8]; 2] {
    match rasterizer {
        Rasterizer::Ramp => [b"Microsoft Direct3D Mono(Ramp) Software Emulation\0", b"Ramp Emulation\0"],
        Rasterizer::Rgb => [b"Microsoft Direct3D RGB Software Emulation\0", b"RGB Emulation\0"],
        Rasterizer::Mmx => [b"Microsoft Direct3D MMX Software Emulation\0", b"MMX Emulation\0"],
        Rasterizer::Hal => [b"Microsoft Direct3D Hardware acceleration through Direct3D HAL\0", b"Direct3D HAL\0"],
        Rasterizer::Tnl => [b"Microsoft Direct3D Hardware Transform and Lighting acceleration capable device\0", b"Direct3D T&L HAL\0"],
    }
}

#[cfg(test)]
mod tests;

/// 行のバイト数を決める、幅と画素のビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// 画素の数。
    pub width: u32,
    /// 画素のビット数 (8 の倍数)。
    pub bpp: u32,
}

/// モードの記述の行のバイト数。
///
/// # 契約
/// - 後: 幅に画素のバイト数を掛けた数 (32 ビットで回る) @kani(ddraw_mode_rows_and_pairs)
#[must_use]
pub const fn row_bytes(Row { width, bpp }: Row) -> u32 {
    width.wrapping_mul(bpp / 8)
}

/// `each` 個ずつ並べた列の `next` 番目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nth {
    /// 通しの番号。
    pub next: usize,
    /// 組ごとの数。
    pub each: usize,
}

/// 外の番号と、組の中の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paired {
    /// 何番目の組か。
    pub outer: usize,
    /// 組の中の番号。
    pub inner: usize,
}

/// 通しの番号を、組と組の中の番号に分ける。
///
/// # 契約
/// - 拒む: 組が空なら `None` @kani(ddraw_mode_rows_and_pairs)
/// - 後: `outer * each + inner == next` で `inner < each` @kani(ddraw_mode_rows_and_pairs)
#[must_use]
pub const fn paired(Nth { next, each }: Nth) -> Option<Paired> {
    match (next.checked_div(each), next.checked_rem(each)) {
        (Some(outer), Some(inner)) => Some(Paired { outer, inner }),
        _ => None,
    }
}
