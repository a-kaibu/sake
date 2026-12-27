//! ゲストのメモリの画像の並びと、要素の型ごとの変え方 (glReadPixels・glDrawPixels・glBitmap、kikizake の opengl の
//! read-*・draw-*・bitmap-*、Windows 実機)。

use sake_geom::Size;
use crate::texture::upload::Elements;
use sake_geom::Span;
use crate::component::INT_SCALE;
use crate::error::GlError;
use crate::format::Kind;
use crate::names::gl_enum;
use crate::number::{narrow, octet, truncated, unsigned, wide, word};
use crate::pixel::{ScaleBias, Store};

mod element;

pub use element::{Element, TypeName};
use element::Word;

gl_enum! {
    /// 画素の成分の並び。
    PixelFormat {
        /// 色の番号。
        ColorIndex = 0x1900,
        /// ステンシルの値。
        StencilIndex = 0x1901,
        /// 奥行き。
        DepthComponent = 0x1902,
        /// 赤。
        Red = 0x1903,
        /// 緑。
        Green = 0x1904,
        /// 青。
        Blue = 0x1905,
        /// アルファ。
        Alpha = 0x1906,
        /// 赤・緑・青。
        Rgb = 0x1907,
        /// 赤・緑・青・アルファ。
        Rgba = 0x1908,
        /// 明るさ。
        Luminance = 0x1909,
        /// 明るさとアルファ。
        LuminanceAlpha = 0x190a,
        /// 青・緑・赤。
        Bgr = 0x80e0,
        /// 青・緑・赤・アルファ。
        Bgra = 0x80e1,
    }
}

/// 画素の一つの成分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// 赤。
    Red,
    /// 緑。
    Green,
    /// 青。
    Blue,
    /// アルファ。
    Alpha,
    /// 明るさ。
    Luminance,
    /// 奥行き。
    Depth,
    /// ステンシルの値。
    Stencil,
    /// 色の番号。
    Index,
}

impl Part {
    /// 色の成分か。
    ///
    /// # 契約
    /// - 後: 赤・緑・青・アルファ・明るさなら真 @test(formats_list_their_parts)
    #[must_use]
    pub(crate) const fn is_color(self) -> bool {
        match self {
            Part::Red | Part::Green | Part::Blue | Part::Alpha | Part::Luminance => true,
            Part::Depth | Part::Stencil | Part::Index => false,
        }
    }
}

impl PixelFormat {
    /// 並びの成分。
    ///
    /// # 契約
    /// - 後: ゲストのメモリの順の成分 (一つから四つ) @test(formats_list_their_parts)
    #[must_use]
    pub const fn parts(self) -> &'static [Part] {
        match self {
            PixelFormat::ColorIndex => &[Part::Index],
            PixelFormat::StencilIndex => &[Part::Stencil],
            PixelFormat::DepthComponent => &[Part::Depth],
            PixelFormat::Red => &[Part::Red],
            PixelFormat::Green => &[Part::Green],
            PixelFormat::Blue => &[Part::Blue],
            PixelFormat::Alpha => &[Part::Alpha],
            PixelFormat::Rgb => &[Part::Red, Part::Green, Part::Blue],
            PixelFormat::Rgba => &[Part::Red, Part::Green, Part::Blue, Part::Alpha],
            PixelFormat::Luminance => &[Part::Luminance],
            PixelFormat::LuminanceAlpha => &[Part::Luminance, Part::Alpha],
            PixelFormat::Bgr => &[Part::Blue, Part::Green, Part::Red],
            PixelFormat::Bgra => &[Part::Blue, Part::Green, Part::Red, Part::Alpha],
        }
    }

    /// 成分が番号 (色の番号かステンシルの値) か。
    ///
    /// # 契約
    /// - 後: 一ビットずつの画像を作れる並びだけが真 @test(images_are_checked_in_the_measured_order)
    const fn indexed(self) -> bool {
        matches!(self, PixelFormat::ColorIndex | PixelFormat::StencilIndex)
    }
}

/// 要素の詰め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packing {
    /// 一画素が一ビット (GL_BITMAP)。
    Bits,
    /// 成分ごとの要素。
    Elements(Element),
}

impl From<TypeName> for Packing {
    fn from(name: TypeName) -> Packing {
        Packing::Elements(match name {
            TypeName::Byte => Element::Byte,
            TypeName::UnsignedByte => Element::UnsignedByte,
            TypeName::Short => Element::Short,
            TypeName::UnsignedShort => Element::UnsignedShort,
            TypeName::Int => Element::Int,
            TypeName::UnsignedInt => Element::UnsignedInt,
            TypeName::Float => Element::Float,
            TypeName::Bitmap => return Packing::Bits,
        })
    }
}

/// 画像を渡す向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// 面からゲストのメモリへ (glReadPixels)。
    Read,
    /// ゲストのメモリから面へ (glDrawPixels)。
    Draw,
}

/// ゲストのメモリの画像。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Image {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 成分の並び。
    pub format: PixelFormat,
    /// 要素の詰め方。
    pub packing: Packing,
}

/// 一行の中の、列の続きのバイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// 画像の先頭からのバイトの位置。
    pub at: u64,
    /// バイト数。
    pub len: u64,
    /// 初めのバイトの中の、初めの画素のビット (一画素が一ビットの画像だけ。他は 0)。
    pub bit: u8,
}

impl Image {
    /// 一つの画素も無い画像。
    pub const NONE: Image = Image { width: 0, height: 0, format: PixelFormat::ColorIndex, packing: Packing::Bits };

    /// glReadPixels と glDrawPixels の引数を確かめる。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]、負の大きさは [`GlError::InvalidValue`]、番号の無い面から番号を読むのと、番号の面に色を描くのと、色を一ビットずつ読むのは [`GlError::InvalidOperation`]、色を一ビットずつ描くのは [`GlError::InvalidEnum`]
    /// - 後: 引数の画像 @test(images_are_checked_in_the_measured_order)
    pub fn new(Size { width, height }: Size<i32>, Elements { format, kind }: Elements, direction: Direction, colors: Kind) -> Result<Image, GlError> {
        let format = PixelFormat::new(format).ok_or(GlError::InvalidEnum)?;
        let packing = Packing::from(TypeName::new(kind).ok_or(GlError::InvalidEnum)?);
        let size = |side: i32| u32::try_from(side).map_err(|_| GlError::InvalidValue);
        let (width, height) = (size(width)?, size(height)?);
        if direction == Direction::Read && format == PixelFormat::ColorIndex && colors != Kind::Index {
            return Err(GlError::InvalidOperation);
        }
        if direction == Direction::Draw && colors == Kind::Index && !format.indexed() && format != PixelFormat::DepthComponent {
            return Err(GlError::InvalidOperation);
        }
        if packing == Packing::Bits && !format.indexed() {
            return Err(match direction {
                Direction::Read => GlError::InvalidOperation,
                Direction::Draw => GlError::InvalidEnum,
            });
        }
        Ok(Image { width, height, format, packing })
    }

    /// 並び `store` の中の、行 `row` の列 `first` から `count` 個のバイト。
    ///
    /// # 契約
    /// - 後: 行は [`Store::row_length`] (0 なら画像の幅) の画素を境に揃えたもの。飛ばす行と画素が先にある @test(rows_follow_the_store)
    #[must_use]
    pub fn piece(&self, store: &Store, row: u32, Span { start: first, len: count }: Span<u32>) -> Piece {
        let length = u64::from(if store.row_length > 0 { store.row_length } else { self.width });
        let align = u64::from(store.alignment.bytes());
        let above = u64::from(store.skip_rows).saturating_add(u64::from(row));
        let left = u64::from(store.skip_pixels).saturating_add(u64::from(first));
        match self.packing {
            Packing::Bits => {
                let stride = align.saturating_mul(length.div_ceil(align.saturating_mul(8)));
                let bit = left % 8;
                let at = above.saturating_mul(stride).saturating_add(left / 8);
                Piece { at, len: bit.saturating_add(u64::from(count)).div_ceil(8), bit: octet(word(bit)) }
            }
            Packing::Elements(element) => {
                let group = self.group(element);
                let bytes = group.saturating_mul(length);
                // 要素が境以上に大きければ揃えない。
                let stride = if width(element) >= align { bytes } else { bytes.next_multiple_of(align) };
                Piece { at: above.saturating_mul(stride).saturating_add(left.saturating_mul(group)), len: u64::from(count).saturating_mul(group), bit: 0 }
            }
        }
    }

    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 成分の数と要素のバイト数の積 (1 から 16) @test(rows_follow_the_store)
    #[must_use]
    pub fn group(&self, element: Element) -> u64 {
        self.format.parts().iter().map(|_| width(element)).fold(0, u64::saturating_add)
    }

    /// 一度に読み書きするバイト数: `whole` なら一画素、他は一つの成分。
    ///
    /// # 契約
    /// - 後: 1 から 16。一画素が一ビットの画像は 1 @test(rows_follow_the_store)
    #[must_use]
    pub fn unit(&self, whole: bool) -> u32 {
        match self.packing {
            Packing::Bits => 1,
            Packing::Elements(element) => word(if whole { self.group(element) } else { width(element) }),
        }
    }
}

/// 要素 `element` のバイト数。
///
/// # 契約
/// - 後: [`Element::bytes`] と同じ数 @test(rows_follow_the_store)
const fn width(element: Element) -> u64 {
    match element.bytes() {
        1 => 1,
        2 => 2,
        _ => 4,
    }
}

/// 一行の要素のバイト `bytes` から、要素を順に取り出す。
///
/// # 契約
/// - 後: 要素ごとの、下のバイトから並べた語。`swap` ならバイトの順を逆に読む @test(words_are_swapped)
#[must_use]
pub fn words(bytes: &[u8], element: Element, swap: bool) -> Vec<Word> {
    let ordered = bytes.chunks_exact(element.bytes()).map(|chunk| {
        let mut word = [0; 4];
        if swap {
            word.iter_mut().zip(chunk.iter().rev()).for_each(|(to, from)| *to = *from);
        } else {
            word.iter_mut().zip(chunk).for_each(|(to, from)| *to = *from);
        }
        word
    });
    ordered.collect()
}

/// 要素 `word` を `to` へ書く。
///
/// # 契約
/// - 後: 下のバイトから `to` の長さだけ。`swap` ならバイトの順を逆に書く @test(words_are_swapped)
#[flux_rs::spec(fn(&mut [u8], [u8; 4], bool))]
pub fn put_word(to: &mut [u8], word: Word, swap: bool) {
    if swap {
        to.iter_mut().rev().zip(word).for_each(|(to, from)| *to = from);
    } else {
        to.iter_mut().zip(word).for_each(|(to, from)| *to = from);
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
