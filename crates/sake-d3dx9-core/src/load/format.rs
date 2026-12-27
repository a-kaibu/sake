//! 画素の形式と、成分の位置と幅。

use super::*;

/// 画素の形式。直し方を実機で測ったもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// D3DFMT_R8G8B8。
    R8G8B8,
    /// D3DFMT_A8R8G8B8。
    A8R8G8B8,
    /// D3DFMT_X8R8G8B8。
    X8R8G8B8,
    /// D3DFMT_R5G6B5。
    R5G6B5,
    /// D3DFMT_X1R5G5B5。
    X1R5G5B5,
    /// D3DFMT_A1R5G5B5。
    A1R5G5B5,
    /// D3DFMT_A4R4G4B4。
    A4R4G4B4,
    /// D3DFMT_A8。
    A8,
    /// D3DFMT_X4R4G4B4。
    X4R4G4B4,
    /// D3DFMT_A8B8G8R8。
    A8B8G8R8,
    /// D3DFMT_X8B8G8R8。
    X8B8G8R8,
    /// D3DFMT_L8。
    L8,
    /// D3DFMT_A8L8。
    A8L8,
    /// D3DFMT_L16。
    L16,
    /// D3DFMT_A16B16G16R16。
    A16B16G16R16,
    /// D3DFMT_A2B10G10R10。
    A2B10G10R10,
    /// D3DFMT_A2R10G10B10。
    A2R10G10B10,
}

/// 成分の位置 (下の桁から何桁目か) と幅。幅が 0 の成分は形式に無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Field {
    pub(super) shift: u32,
    pub(super) width: u32,
}

pub(super) const fn field(shift: u32, width: u32) -> Field {
    Field { shift, width }
}

/// 無い成分。
pub(super) const NONE: Field = field(0, 0);

impl Format {
    /// 全ての形式。
    pub const ALL: [Format; 17] = [
        Format::R8G8B8,
        Format::A8R8G8B8,
        Format::X8R8G8B8,
        Format::R5G6B5,
        Format::X1R5G5B5,
        Format::A1R5G5B5,
        Format::A4R4G4B4,
        Format::A8,
        Format::X4R4G4B4,
        Format::A8B8G8R8,
        Format::X8B8G8R8,
        Format::L8,
        Format::A8L8,
        Format::L16,
        Format::A16B16G16R16,
        Format::A2B10G10R10,
        Format::A2R10G10B10,
    ];

    /// D3DFORMAT の値。
    ///
    /// # 契約
    /// - 後: [`Format::from_code`] の逆 @test(codes_round_trip)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Format::R8G8B8 => 20,
            Format::A8R8G8B8 => 21,
            Format::X8R8G8B8 => 22,
            Format::R5G6B5 => 23,
            Format::X1R5G5B5 => 24,
            Format::A1R5G5B5 => 25,
            Format::A4R4G4B4 => 26,
            Format::A8 => 28,
            Format::X4R4G4B4 => 30,
            Format::A8B8G8R8 => 32,
            Format::X8B8G8R8 => 33,
            Format::L8 => 50,
            Format::A8L8 => 51,
            Format::L16 => 81,
            Format::A16B16G16R16 => 36,
            Format::A2B10G10R10 => 31,
            Format::A2R10G10B10 => 35,
        }
    }

    /// D3DFORMAT の値の形式。直し方を測っていない形式は `None`。
    ///
    /// # 契約
    /// - 拒む: 測っていない値は `None`
    /// - 後: その値の形式 @test(codes_round_trip)
    #[must_use]
    pub fn from_code(code: u32) -> Option<Format> {
        Format::ALL.into_iter().find(|format| format.code() == code)
    }

    /// 幅 `width` 画素の一行のバイト数。
    ///
    /// # 契約
    /// - 後: 幅掛ける [`Format::bytes`] (収まらなければ最大で止まる) @test(rows_hold_every_pixel)
    #[must_use]
    pub const fn row_bytes(self, width: u32) -> u32 {
        width.saturating_mul(self.bytes())
    }

    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 1 から 8 @test(encoded_pixels_have_the_formats_size)
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Format::A8 | Format::L8 => 1,
            Format::R5G6B5 | Format::X1R5G5B5 | Format::A1R5G5B5 | Format::A4R4G4B4 | Format::X4R4G4B4 | Format::A8L8 | Format::L16 => 2,
            Format::R8G8B8 => 3,
            Format::A8R8G8B8 | Format::X8R8G8B8 | Format::A8B8G8R8 | Format::X8B8G8R8 | Format::A2B10G10R10 | Format::A2R10G10B10 => 4,
            Format::A16B16G16R16 => 8,
        }
    }

    /// A・R・G・B の成分の位置。輝度の形式は赤の位置に輝度を置き、緑と青は無い。
    pub(super) const fn fields(self) -> [Field; 4] {
        match self {
            Format::R8G8B8 | Format::X8R8G8B8 => [NONE, field(16, 8), field(8, 8), field(0, 8)],
            Format::A8R8G8B8 => [field(24, 8), field(16, 8), field(8, 8), field(0, 8)],
            Format::R5G6B5 => [NONE, field(11, 5), field(5, 6), field(0, 5)],
            Format::X1R5G5B5 => [NONE, field(10, 5), field(5, 5), field(0, 5)],
            Format::A1R5G5B5 => [field(15, 1), field(10, 5), field(5, 5), field(0, 5)],
            Format::A4R4G4B4 => [field(12, 4), field(8, 4), field(4, 4), field(0, 4)],
            Format::X4R4G4B4 => [NONE, field(8, 4), field(4, 4), field(0, 4)],
            Format::A8 => [field(0, 8), NONE, NONE, NONE],
            Format::A8B8G8R8 => [field(24, 8), field(0, 8), field(8, 8), field(16, 8)],
            Format::X8B8G8R8 => [NONE, field(0, 8), field(8, 8), field(16, 8)],
            Format::L8 => [NONE, field(0, 8), NONE, NONE],
            Format::A8L8 => [field(8, 8), field(0, 8), NONE, NONE],
            Format::L16 => [NONE, field(0, 16), NONE, NONE],
            Format::A16B16G16R16 => [field(48, 16), field(0, 16), field(16, 16), field(32, 16)],
            Format::A2B10G10R10 => [field(30, 2), field(0, 10), field(10, 10), field(20, 10)],
            Format::A2R10G10B10 => [field(30, 2), field(20, 10), field(10, 10), field(0, 10)],
        }
    }

    /// どの成分も 8 ビット以下か。
    pub(super) fn narrow(self) -> bool {
        self.fields().iter().all(|at| at.width <= 8)
    }

    pub(super) const fn luminance(self) -> bool {
        matches!(self, Format::L8 | Format::A8L8 | Format::L16)
    }

    /// この形式の画素の色 `color` が色抜きの色 `key` (A8R8G8B8) と同じか。16 ビットの成分は `key` の 8 ビットの値の 257 倍と
    /// 比べ、他の形式は画素を 8 ビットに丸めて比べる (guest/d3dxtexwide.golden の色抜き)。
    pub(super) fn matches_key(self, color: [f32; 4], key: u32) -> bool {
        match self {
            Format::L16 | Format::A16B16G16R16 => {
                let [blue, green, red, alpha] = key.to_le_bytes();
                let widened: Vec<u8> = [red, green, blue, alpha].into_iter().flat_map(|value| [value, value]).collect();
                Format::A16B16G16R16.encode(color, 0.5, Precision::Double).as_slice() == widened
            }
            Format::R8G8B8
            | Format::A8R8G8B8
            | Format::X8R8G8B8
            | Format::R5G6B5
            | Format::X1R5G5B5
            | Format::A1R5G5B5
            | Format::A4R4G4B4
            | Format::A8
            | Format::X4R4G4B4
            | Format::A8B8G8R8
            | Format::X8B8G8R8
            | Format::L8
            | Format::A8L8
            | Format::A2B10G10R10
            | Format::A2R10G10B10 => {
                let [b0, b1, b2, b3, ..] = Format::A8R8G8B8.encode(color, 0.5, Precision::Double);
                u32::from_le_bytes([b0, b1, b2, b3]) == key
            }
        }
    }

    /// 一画素のバイトを A・R・G・B にする。無い成分は、アルファが 1、色が 0 (A8 の色は 0、輝度は三色とも同じ)。
    ///
    /// # 契約
    /// - 前: `pixel` は [`Format::bytes`] 個 @caller
    /// - 後: 各成分は 0 から 1 @test(decoded_colors_are_in_range)
    #[must_use]
    pub fn decode(self, pixel: &[u8]) -> [f32; 4] {
        let word = word_of(pixel);
        let [alpha, red, green, blue] = self.fields().map(|at| part(word, at));
        let color = if self.luminance() { [red, red, red] } else { [red, green, blue].map(|value| value.absent(Absent::Unset, 0.0)).map(Some) };
        let [red, green, blue] = color.map(|value| value.absent(Absent::Unset, 0.0));
        [alpha.absent(Absent::Unset, 1.0), red, green, blue]
    }

    /// A・R・G・B の画素を、切り捨ての前に `bias` を足してこの形式のバイトにする。`precision` は掛けて足す計算の幅。
    ///
    /// # 契約
    /// - 後: [`Format::bytes`] 個が有効な八バイト。成分は `floor(値 * 最大 + bias)` を 0 と最大の間に止めたもの。無い成分の桁は 0 @test(encoded_pixels_have_the_formats_size) @test(decoding_an_encoded_pixel_keeps_it)
    #[must_use]
    pub fn encode(self, [alpha, red, green, blue]: [f32; 4], bias: f32, precision: Precision) -> [u8; 8] {
        let [red_weight, green_weight, blue_weight] = LUMINANCE;
        let red = if self.luminance() { red * red_weight + green * green_weight + blue * blue_weight } else { red };
        let word = self.fields().into_iter().zip([alpha, red, green, blue]).fold(0u64, |word, (at, value)| {
            if at.width == 0 {
                return word;
            }
            word | (u64::from(quantized(value, at.width, bias, precision)) << at.shift)
        });
        word.to_le_bytes()
    }
}
