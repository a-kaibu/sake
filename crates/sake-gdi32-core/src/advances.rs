//! 文字の幅の関数 (GetCharWidth と GetCharABCWidths の一族) の、範囲の受け付けと値の形。

use sake_winapi::error::WinError;

use crate::cases::Gdi32Case;

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

/// 関数の書く値の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 送り幅 (INT)。
    Whole,
    /// 送り幅の 16 分の 1 (FLOAT)。
    Sixteenth,
    /// 前の隙間・字の幅・後ろの隙間 (INT)。
    Sides,
    /// 前の隙間・字の幅・後ろの隙間 (FLOAT)。
    FloatSides,
}

impl Shape {
    /// 三つの幅を書く形か。
    #[must_use]
    pub const fn has_sides(self) -> bool {
        matches!(self, Self::Sides | Self::FloatSides)
    }

    /// 0 個の並びの答え: 送り幅の関数は TRUE、ABC の関数は FALSE。
    #[must_use]
    pub const fn none_listed(self) -> u32 {
        match self {
            Self::Whole => 1,
            Self::Sixteenth | Self::Sides | Self::FloatSides => 0,
        }
    }

    /// 一つの字の値 `[前の隙間, 幅, 後ろの隙間]` を、この形のバイトにして `bytes` の後ろへ足す。
    ///
    /// # Errors
    ///
    /// 浮動小数点の形で、16 ビットに収まらない値。
    pub fn append(self, values: [i32; 3], bytes: &mut Vec<u8>) -> Result<(), Gdi32Case> {
        let [_, width, _] = values;
        match self {
            Self::Whole => bytes.extend_from_slice(&width.to_le_bytes()),
            Self::Sixteenth => bytes.extend_from_slice(&sixteenth_bytes(width).ok_or(Gdi32Case::TooWide)?),
            Self::Sides => {
                for value in values {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
            }
            Self::FloatSides => {
                for value in values {
                    bytes.extend_from_slice(&float_bytes(value).ok_or(Gdi32Case::TooWide)?);
                }
            }
        }
        Ok(())
    }
}

/// 文字の範囲の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// 文字集合のバイト (0xFF を超える値は 2 バイトの字)。
    Bytes,
    /// UTF-16 の単位。
    Units,
}

/// 頼まれた文字の番号の範囲 (両端を含む)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Codes {
    /// 始まり。
    pub first: u32,
    /// 終わり。
    pub last: u32,
}

impl Codes {
    /// A の関数が受け取れるか: 上のバイトの同じ範囲だけ。2 バイトの文字集合 (`double`) でなければ 0xFF まで。
    #[must_use]
    pub const fn in_bytes(self, double: bool) -> bool {
        self.first <= self.last && self.first >> 8 == self.last >> 8 && (self.last <= 0xFF || double && self.last <= 0xFFFF)
    }

    /// W の関数が受け取れるか。ABC の関数は 0xFFFF を超える番号も受け取り、下の 16 ビットの文字と読む。
    #[must_use]
    pub const fn in_units(self, shape: Shape) -> bool {
        self.first <= self.last && (self.last <= 0xFFFF || shape.has_sides())
    }

    /// DC でないハンドルに答える最後のエラー。
    #[must_use]
    pub const fn no_dc_error(self, reading: Reading, shape: Shape) -> WinError {
        let (taken, narrow) = match reading {
            Reading::Bytes => (self.in_bytes(false), true),
            Reading::Units => (self.in_units(shape), self.last < 0x80),
        };
        if !taken || narrow && !shape.has_sides() { WinError::INVALID_PARAMETER } else { WinError::INVALID_HANDLE }
    }
}

/// 32 ビットの浮動小数点の値にした画素の数。16 ビットに収まらなければ `None`。
#[must_use]
pub fn float_bytes(pixels: i32) -> Option<[u8; 4]> {
    i16::try_from(pixels).ok().map(|pixels| f32::from(pixels).to_le_bytes())
}

/// 画素の数の 16 分の 1 の 32 ビットの浮動小数点の値。16 ビットに収まらなければ `None`。
#[must_use]
pub fn sixteenth_bytes(pixels: i32) -> Option<[u8; 4]> {
    i16::try_from(pixels).ok().map(|pixels| (f32::from(pixels) / 16.0).to_le_bytes())
}

/// グリフの番号の並びの、`first` から `at` 個先の番号。16 ビットに収まらなければ `None`。
#[must_use]
pub fn numbered(Codes { first, last: at }: Codes) -> Option<u16> {
    u16::try_from(first.checked_add(at)?).ok()
}

/// `count` 個のグリフの番号の並びのバイト数。ホストの大きさを越えれば `None`。
#[must_use]
pub fn glyph_list_bytes(count: u32) -> Option<usize> {
    usize::try_from(count).ok()?.checked_mul(2)
}

/// 字の下の 16 ビットの UTF-16 の単位。
#[must_use]
pub const fn unit_of(code: u32) -> u16 {
    let [low, high, _, _] = code.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 字の絵のある所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inked {
    /// 送り始めから左の端まで。
    pub left: i32,
    /// 幅。
    pub width: i32,
}

/// 字の送り幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Advance(pub i32);

impl Advance {
    /// 前の隙間・字の幅・後ろの隙間 (和は送り幅)。後ろの隙間が 32 ビットを越えれば `None`。
    #[must_use]
    pub fn split(self, Inked { left, width }: Inked) -> Option<[i32; 3]> {
        let after = self.0.checked_sub(left)?.checked_sub(width)?;
        Some([left, width, after])
    }
}

/// 灯る列の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Columns {
    /// 左の端。
    pub left: i64,
    /// 右の端の次。
    pub right: i64,
}

impl Columns {
    /// 左の端と、太らせる幅 `over` を足した幅の字。32 ビットを越えれば `None`。
    #[must_use]
    pub fn inked(self, over: u32) -> Option<Inked> {
        // 列の幅が無くなる細い字も、幅は 1 (Windows 実機 guest/abcwest.golden の高さ -8 の「l」)。
        let width = self.right.checked_sub(self.left)?.checked_add(i64::from(over))?.max(1);
        Some(Inked { left: i32::try_from(self.left).ok()?, width: i32::try_from(width).ok()? })
    }
}
