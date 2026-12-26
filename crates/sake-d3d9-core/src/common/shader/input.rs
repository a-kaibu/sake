//! 頂点の流れのバイトから、入力のレジスターの値を作る。
//!
//! 実機 (guest/d3d8vsout.golden) の読み方: 無い成分は (0, 0, 0, 1) で埋める。D3DCOLOR は青・緑・赤・不透明度のバイトを 255 で割って
//! (赤, 緑, 青, 不透明度) に並べ、UBYTE4 と SHORT は数のまま読む。

#[cfg(test)]
mod tests;

use super::Value;

/// 入力の一つの値の形 (D3DVSDT_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// FLOAT1。
    Float1,
    /// FLOAT2。
    Float2,
    /// FLOAT3。
    Float3,
    /// FLOAT4。
    Float4,
    /// D3DCOLOR。
    Color,
    /// UBYTE4。
    Bytes4,
    /// SHORT2。
    Short2,
    /// SHORT4。
    Short4,
}

/// 無い成分を埋める値。
const EMPTY: Value = [0.0, 0.0, 0.0, 1.0];

impl Format {
    /// D3DVSDT の番号の形。
    #[must_use]
    pub const fn of(number: u32) -> Option<Format> {
        match number {
            0 => Some(Format::Float1),
            1 => Some(Format::Float2),
            2 => Some(Format::Float3),
            3 => Some(Format::Float4),
            4 => Some(Format::Color),
            5 => Some(Format::Bytes4),
            6 => Some(Format::Short2),
            7 => Some(Format::Short4),
            _ => None,
        }
    }

    /// 流れの中のバイト数。
    #[must_use]
    pub const fn size(self) -> u32 {
        match self {
            Format::Float1 | Format::Color | Format::Bytes4 | Format::Short2 => 4,
            Format::Float2 | Format::Short4 => 8,
            Format::Float3 => 12,
            Format::Float4 => 16,
        }
    }

    /// `bytes` の初めの値を読む。
    ///
    /// # 契約
    /// - 拒む: `bytes` が [`Format::size`] に足りなければ `None`
    /// - 後: 読んだ成分と、無い成分の (0, 0, 0, 1) @test(sake_d3d9_core::common::shader::input::floats_read_back)
    ///
    /// 篩型で絞らない: どのバイトでも
    #[must_use]
    pub fn read(self, bytes: &[u8]) -> Option<Value> {
        let size = usize::try_from(self.size()).ok()?;
        let bytes = bytes.get(..size)?;
        let mut value = EMPTY;
        match self {
            Format::Float1 | Format::Float2 | Format::Float3 | Format::Float4 => {
                for (slot, word) in value.iter_mut().zip(bytes.as_chunks::<4>().0) {
                    *slot = f32::from_le_bytes(*word);
                }
            }
            Format::Color => {
                let [blue, green, red, alpha] = *bytes.first_chunk::<4>()?;
                value = [red, green, blue, alpha].map(|byte| f32::from(byte) * (1.0 / 255.0));
            }
            Format::Bytes4 => value = (*bytes.first_chunk::<4>()?).map(f32::from),
            Format::Short2 | Format::Short4 => {
                for (slot, pair) in value.iter_mut().zip(bytes.as_chunks::<2>().0) {
                    *slot = f32::from(i16::from_le_bytes(*pair));
                }
            }
        }
        Some(value)
    }
}
