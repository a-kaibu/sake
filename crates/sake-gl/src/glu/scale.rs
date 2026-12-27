//! glu32 の画像の拡大縮小 (gluScaleImage と gluBuild*Mipmaps)。成分は 16 ビットにして持つ (Windows 実機、
//! docs/measured/opengl32.md)。

use sake_num::{Absent, OrAbsent};

use crate::image::{Element, Image, Packing, Piece, PixelFormat, TypeName, words};
use crate::number::{index, narrow, whole, word};
use crate::pixel::{Alignment, Store};

mod sheet;

pub use sheet::Sheet;

/// gluBuild*Mipmaps が段を glTexImage に渡すときの型の語 (GL_UNSIGNED_SHORT)。成分を 16 ビットのまま渡す。
pub const LEVEL_TYPE: u32 = 0x1403;

/// 画像 `image` の、並び `store` の中の行 `line`。glu は、一画素が一ビットの画像でも、成分の数だけのビットを並べる。
///
/// # 契約
/// - 後: 要素の画像は [`Image::piece`]。一ビットの画像は、幅・行の長さ・飛ばす画素を成分の数の倍にした [`Image::piece`] @test(bitmaps_hold_a_bit_for_each_part)
#[must_use]
pub fn row_piece(image: &Image, store: &Store, line: u32) -> Piece {
    let parts = match image.packing {
        // 成分は多くて 4 つ。
        Packing::Bits => image.format.parts().iter().fold(0, |sum: u32, _| sum.saturating_add(1)),
        Packing::Elements(_) => 1,
    };
    let stretched = Image { width: image.width.saturating_mul(parts), ..*image };
    let store = Store { row_length: store.row_length.saturating_mul(parts), skip_pixels: store.skip_pixels.saturating_mul(parts), ..*store };
    stretched.piece(&store, line, sake_geom::Span { start: 0, len: stretched.width })
}

/// 画像の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
}

/// gluScaleImage と gluBuild*Mipmaps が返す誤り (GLU_INVALID_ENUM など)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 知らない形式か型。
    Enum,
    /// 使えない大きさ。
    Value,
    /// 持てない大きさの画像。
    Memory,
    /// glBegin と glEnd の間か、今の文脈が無い。
    Unready,
}

impl Refusal {
    /// 関数の返す値。
    ///
    /// # 契約
    /// - 後: Windows の返す値 @test(refusals_have_the_measured_values)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Refusal::Enum => 100_900,
            Refusal::Value => 100_901,
            Refusal::Memory => 100_902,
            Refusal::Unready => 0x505,
        }
    }
}

/// 画像の形式と型の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words {
    /// 形式 (GL_RGB など)。
    pub format: u32,
    /// 型 (GL_FLOAT など)。
    pub kind: u32,
}

/// 形式と型の語 `words` の、大きさ `size` の画像。
///
/// # 契約
/// - 拒む: 知らない形式か型は [`Refusal::Enum`] @test(refusals_have_the_measured_values)
/// - 後: 大きさ `size` の画像
pub fn image_of(Words { format, kind }: Words, size: Extent) -> Result<Image, Refusal> {
    let (Some(format), Some(name)) = (PixelFormat::new(format), TypeName::new(kind)) else { return Err(Refusal::Enum) };
    Ok(Image { width: size.width, height: size.height, format, packing: Packing::from(name) })
}

/// 持てる成分の数の上限。超える大きさは、32 ビットのプロセスで領域を確保できない。
const LIMIT: u64 = 1 << 28;

impl Extent {
    /// 成分が `parts` 個の画像の、成分の数。
    ///
    /// # 契約
    /// - 後: 三つの数の積。2^28 を超えれば `None` @test(huge_images_are_refused)
    #[must_use]
    pub fn values(self, parts: usize) -> Option<usize> {
        let Ok(parts) = u64::try_from(parts) else { return None };
        let count = u64::from(self.width).saturating_mul(u64::from(self.height)).saturating_mul(parts);
        (count <= LIMIT).then(|| index(word(count)))
    }

    /// gluBuild*Mipmaps の初めの段の大きさ: 一番近い 2 のべき乗 (間は上) で、`largest` まで。
    ///
    /// # 契約
    /// - 後: 幅と高さは `largest` 以下の 2 のべき乗 @test(sizes_round_to_the_nearest_power)
    #[must_use]
    pub fn rounded(self, largest: u32) -> Extent {
        let nearest = |side: u32| {
            let low = 1_u32.checked_shl(side.max(1).ilog2()).absent(Absent::PastEnd, 1);
            let high = low.saturating_mul(2);
            if side.saturating_mul(2) >= low.saturating_mul(3) { high.min(largest) } else { low.min(largest) }
        };
        Extent { width: nearest(self.width), height: nearest(self.height) }
    }

    /// 次の段の大きさ。
    ///
    /// # 契約
    /// - 後: 幅と高さは半分 (1 より小さくしない)。どちらも 1 なら `None` @test(levels_halve_down_to_one)
    #[must_use]
    pub(crate) fn smaller(self) -> Option<Extent> {
        (self.width > 1 || self.height > 1).then(|| Extent { width: (self.width / 2).max(1), height: (self.height / 2).max(1) })
    }
}

/// 色の番号とステンシルの値は、倍率を掛けないでそのまま持つ。
///
/// # 契約
/// - 後: 色の番号かステンシルの値なら真 @test(elements_become_sixteen_bits)
#[must_use]
pub const fn indexed(format: PixelFormat) -> bool {
    matches!(format, PixelFormat::ColorIndex | PixelFormat::StencilIndex)
}

/// 整数の下の 16 ビット。
///
/// # 契約
/// - 後: 0 の方へ切り捨てた整数の下の 16 ビット。NaN と 64 ビットを超える値は 0 @test(elements_become_sixteen_bits)
fn low(value: f64) -> u16 {
    // 範囲の外は、x87 の整数への変換の「不定」の値 (0x8000000000000000) の下の 16 ビット。
    if value.abs() >= 9_223_372_036_854_775_808.0 {
        return 0;
    }
    let [first, second, ..] = whole(value).to_le_bytes();
    u16::from_le_bytes([first, second])
}

/// 要素の数 `number` (型は `element`) の 16 ビットの成分。
///
/// # 契約
/// - 後: 色は型の最も大きい値がほぼ 65535 になる倍率 (符号の付いた型は負の数が回り込む)。`indexed` はそのまま @test(elements_become_sixteen_bits)
#[must_use]
pub fn widen(element: Element, number: f64, indexed: bool) -> u16 {
    if indexed {
        // 小数の番号は 32 ビットの整数への変換で、範囲の外は 0。
        let outside = element == Element::Float && number.abs() >= 2_147_483_648.0;
        return if outside { 0 } else { low(number) };
    }
    match element {
        Element::UnsignedByte => low(number * 257.0),
        Element::Byte => low(number * 516.0),
        Element::UnsignedShort => low(number),
        Element::Short => low(number * 2.0),
        Element::UnsignedInt => low((number / 65536.0).floor()),
        Element::Int => low((number / 32768.0).floor()),
        Element::Float => low(f64::from(narrow(number) * 65535.0)),
    }
}

/// 16 ビットの成分 `value` の要素。
///
/// # 契約
/// - 後: [`widen`] の逆向きの倍率 (切り捨て)。`indexed` は数をそのまま型にする @test(elements_become_sixteen_bits)
#[must_use]
pub fn narrowed(element: Element, value: u16, indexed: bool) -> [u8; 4] {
    if indexed {
        return match element {
            Element::Float => f32::from(value).to_le_bytes(),
            Element::Byte | Element::UnsignedByte | Element::Short | Element::UnsignedShort | Element::Int | Element::UnsignedInt => u32::from(value).to_le_bytes(),
        };
    }
    let wide = u32::from(value).wrapping_mul(65537);
    match element {
        Element::UnsignedByte => u32::from(value >> 8).to_le_bytes(),
        Element::Byte => u32::from(value >> 9).to_le_bytes(),
        Element::UnsignedShort => u32::from(value).to_le_bytes(),
        Element::Short => u32::from(value >> 1).to_le_bytes(),
        Element::UnsignedInt => wide.to_le_bytes(),
        Element::Int => (wide >> 1).to_le_bytes(),
        Element::Float => (f32::from(value) / 65535.0).to_le_bytes(),
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
