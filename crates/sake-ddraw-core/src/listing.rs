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
