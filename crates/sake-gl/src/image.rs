//! ゲストのメモリの画像の並びと、要素の型ごとの変え方 (glReadPixels・glDrawPixels・glBitmap、kikizake の opengl の
//! read-*・draw-*・bitmap-*、Windows 実機)。

use crate::component::INT_SCALE;
use crate::error::GlError;
use crate::format::Kind;
use crate::names::gl_enum;
use crate::number::{narrow, octet, truncated, unsigned, wide, word};
use crate::pixel::{ScaleBias, Store};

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
    pub const fn is_color(self) -> bool {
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
    ///
    /// 篩型で絞らない: 成分の数は並びの表が決める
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

gl_enum! {
    /// 要素の型の語。
    TypeName {
        /// 符号の付いた 8 ビット。
        Byte = 0x1400,
        /// 符号の無い 8 ビット。
        UnsignedByte = 0x1401,
        /// 符号の付いた 16 ビット。
        Short = 0x1402,
        /// 符号の無い 16 ビット。
        UnsignedShort = 0x1403,
        /// 符号の付いた 32 ビット。
        Int = 0x1404,
        /// 符号の無い 32 ビット。
        UnsignedInt = 0x1405,
        /// 単精度。
        Float = 0x1406,
        /// 一画素が一ビット。
        Bitmap = 0x1a00,
    }
}

/// 一つの要素の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    /// 符号の付いた 8 ビット。
    Byte,
    /// 符号の無い 8 ビット。
    UnsignedByte,
    /// 符号の付いた 16 ビット。
    Short,
    /// 符号の無い 16 ビット。
    UnsignedShort,
    /// 符号の付いた 32 ビット。
    Int,
    /// 符号の無い 32 ビット。
    UnsignedInt,
    /// 単精度。
    Float,
}

/// 要素のメモリのバイト (小さい型は初めの方だけ)。
type Word = [u8; 4];

impl Element {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4 @test(elements_come_back_as_measured)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> usize{bytes: 1 <= bytes && bytes <= 4})]
    pub const fn bytes(self) -> usize {
        match self {
            Element::Byte | Element::UnsignedByte => 1,
            Element::Short | Element::UnsignedShort => 2,
            Element::Int | Element::UnsignedInt | Element::Float => 4,
        }
    }

    /// 0 から 1 の成分 `value` の要素。
    ///
    /// # 契約
    /// - 後: 符号の無い 8 ビットだけは四捨五入、他は単精度で倍率を掛けて切り捨てる。単精度はそのまま @test(elements_come_back_as_measured)
    #[must_use]
    pub fn from_component(self, value: f32) -> Word {
        let small = |value: f32| truncated(value.floor()).to_le_bytes();
        match self {
            Element::Byte => small(value * 127.5),
            Element::UnsignedByte => small(value * 255.0 + 0.5),
            Element::Short => small(value * 32767.5),
            Element::UnsignedShort => small(value * 65535.0),
            Element::Int => truncated(value * 2_147_482_496.0).to_le_bytes(),
            Element::UnsignedInt => unsigned(value * 4_294_964_992.0).to_le_bytes(),
            Element::Float => value.to_le_bytes(),
        }
    }

    /// テクスチャの、0 から 1 の成分 `value` の要素。
    ///
    /// # 契約
    /// - 後: 符号の無い 16 ビットは四捨五入、他は [`Element::from_component`] と同じ @test(elements_come_back_as_measured) @test(sake::guests gltexel::the_default_host_matches_windows)
    #[must_use]
    pub fn from_texel(self, value: f32) -> Word {
        if self == Element::UnsignedShort { truncated((value * 65535.0 + 0.5).floor()).to_le_bytes() } else { self.from_component(value) }
    }

    /// 番号 `word` の要素。
    ///
    /// # 契約
    /// - 後: 符号の付いた型は番号の下の 7・15・31 ビット、他は下から入るだけ。単精度は最も近い値 @test(elements_come_back_as_measured)
    ///
    /// 篩型で絞らない: どの番号でも
    #[must_use]
    pub fn from_index(self, word: u32) -> Word {
        match self {
            Element::Byte => (word & 0x7f).to_le_bytes(),
            Element::Short => (word & 0x7fff).to_le_bytes(),
            Element::Int => (word & 0x7fff_ffff).to_le_bytes(),
            Element::UnsignedByte | Element::UnsignedShort | Element::UnsignedInt => word.to_le_bytes(),
            Element::Float => narrow(f64::from(word)).to_le_bytes(),
        }
    }

    /// 要素 `word` の数。
    ///
    /// # 契約
    /// - 後: 型の通りに読んだ整数か単精度の値 @test(elements_become_the_measured_values)
    ///
    /// 篩型で絞らない: どの語でも (小さい型は初めのバイトだけを読む)
    #[must_use]
    pub fn number(self, word: Word) -> f64 {
        let [low, high, ..] = word;
        match self {
            Element::Byte => f64::from(low.cast_signed()),
            Element::UnsignedByte => f64::from(low),
            Element::Short => f64::from(i16::from_le_bytes([low, high])),
            Element::UnsignedShort => f64::from(u16::from_le_bytes([low, high])),
            Element::Int => f64::from(i32::from_le_bytes(word)),
            Element::UnsignedInt => f64::from(u32::from_le_bytes(word)),
            Element::Float => f64::from(f32::from_le_bytes(word)),
        }
    }

    /// 要素 `word` の、色の成分としての値。
    ///
    /// # 契約
    /// - 後: 符号の無い整数は最も大きい値で割り、符号の付いた整数は 2 倍に 1 を足して割る。32 ビットの整数は単精度にして、割る代わりに [`INT_SCALE`] を掛ける。単精度は NaN なら 0、無限大なら ±1、他はそのまま @test(elements_become_the_measured_values)
    #[must_use]
    pub fn component(self, word: Word) -> f64 {
        let number = self.number(word);
        match self {
            Element::UnsignedByte => number / 255.0,
            Element::Byte => (2.0 * number + 1.0) / 255.0,
            Element::UnsignedShort => number / 65535.0,
            Element::Short => (2.0 * number + 1.0) / 65535.0,
            Element::UnsignedInt => f64::from(narrow(number) * INT_SCALE),
            Element::Int => f64::from(narrow(2.0 * number + 1.0) * INT_SCALE),
            Element::Float if number.is_nan() => 0.0,
            Element::Float if number.is_infinite() => number.signum(),
            Element::Float => number,
        }
    }

    /// 奥行きの画像の要素 `word` を `change` で変えた、窓の奥行きの固定小数点 (2 の 32 乗が 1)。
    ///
    /// # 契約
    /// - 後: 変えない符号の無い 32 ビットは一番下のビットだけを落とした語、他は 0 から 1 にした単精度の値の 2^31 倍を切り捨てて 2 倍した語 @test(depth_elements_become_fixed_points)
    ///
    /// 篩型で絞らない: どの語でも
    #[must_use]
    pub fn depth(self, word: Word, change: ScaleBias) -> u64 {
        let number = self.number(word);
        let single = narrow(number);
        let value = match self {
            Element::Byte => (2.0 * single + 1.0) / 255.0,
            Element::UnsignedByte => single / 255.0,
            Element::Short => (2.0 * single + 1.0) * (1.0 / 65535.0),
            Element::UnsignedShort => single / 65535.0,
            Element::Int => single * (1.0 / 2_147_482_624.0),
            Element::UnsignedInt if change == ScaleBias::NONE => return u64::from(u32::from_le_bytes(word) & !1),
            Element::UnsignedInt => narrow(number / 4_294_967_295.0),
            Element::Float => single,
        };
        let value = value * change.scale + change.bias;
        wide(f64::from(value.clamp(0.0, 1.0) * 2_147_483_648.0)) << 1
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
    ///
    /// 篩型で絞らない: ゲストの渡すどの語でも (知らない語は拒む)
    pub fn new([width, height]: [i32; 2], format: u32, kind: u32, direction: Direction, colors: Kind) -> Result<Image, GlError> {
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
    ///
    /// 篩型で絞らない: どの行と列でも (64 ビットで数えて端で止める)
    #[must_use]
    pub fn piece(&self, store: &Store, row: u32, first: u32, count: u32) -> Piece {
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
    ///
    /// 篩型で絞らない: 成分の数は並びの表が決める
    #[must_use]
    pub fn group(&self, element: Element) -> u64 {
        self.format.parts().iter().map(|_| width(element)).fold(0, u64::saturating_add)
    }

    /// 一度に読み書きするバイト数: `whole` なら一画素、他は一つの成分。
    ///
    /// # 契約
    /// - 後: 1 から 16。一画素が一ビットの画像は 1 @test(rows_follow_the_store)
    ///
    /// 篩型で絞らない: 画像の並びが決める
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
///
/// 篩型で絞らない: 四つの数の一つを返すだけ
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (要素に満たない余りは捨てる)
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
/// - 変える: to
///
/// 篩型で絞らない: 切れ端はどの長さでも (要素の長さだけを渡す)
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
mod tests {
    use super::{Direction, Element, Image, Packing, Part, PixelFormat, TypeName, put_word, words};
    use crate::number::narrow;
    use crate::error::GlError;
    use crate::format::Kind;
    use crate::pixel::{Alignment, ScaleBias, Store};

    #[test]
    fn formats_list_their_parts() {
        assert_eq!(PixelFormat::Bgra.parts(), [Part::Blue, Part::Green, Part::Red, Part::Alpha]);
        assert_eq!(PixelFormat::ALL.iter().filter(|format| format.parts().iter().all(|part| part.is_color())).count(), 10);
        assert!(PixelFormat::ALL.iter().all(|format| (1..=4).contains(&format.parts().len())));
    }

    #[test]
    fn elements_come_back_as_measured() {
        // 0.5 を読んだ値 (read-*): 符号の無い 8 ビットだけが四捨五入。
        let read = [Element::Byte, Element::UnsignedByte, Element::Short, Element::UnsignedShort, Element::Int, Element::UnsignedInt].map(|kind| i32::from_le_bytes(kind.from_component(0.5)));
        assert_eq!(read, [63, 128, 16383, 32767, 1_073_741_248, 2_147_482_496]);
        assert_eq!(Element::UnsignedInt.from_component(1.0), 4_294_964_992u32.to_le_bytes());
        assert_eq!(Element::Float.from_component(0.25), 0.25f32.to_le_bytes());
        assert_eq!([Element::Byte, Element::Short, Element::Int].map(|kind| u32::from_le_bytes(kind.from_index(u32::MAX))), [0x7f, 0x7fff, 0x7fff_ffff]);
        assert_eq!(Element::Float.from_index(3), 3f32.to_le_bytes());
        assert_eq!([Element::Byte, Element::Short, Element::Float].map(Element::bytes), [1, 2, 4]);
    }

    #[test]
    fn elements_become_the_measured_values() {
        assert_eq!(Element::Byte.component([0x80, 0, 0, 0]), -1.0);
        assert_eq!(Element::UnsignedShort.component([0xff, 0xff, 0, 0]), 1.0);
        assert_eq!([f32::NAN, f32::NEG_INFINITY, 2.0].map(|value| Element::Float.component(value.to_le_bytes())), [0.0, -1.0, 2.0]);
        let wide = |kind: Element, word: u32| narrow(kind.component(word.to_le_bytes())).to_bits();
        assert_eq!([wide(Element::UnsignedInt, 0x8c6f_5235), wide(Element::Int, 0x00e3_c6a9)], [0x3f0c_6f56, 0x3be3_c6b1]);
        assert_eq!(Element::Int.number((-5i32).to_le_bytes()), -5.0);
    }

    #[test]
    fn depth_elements_become_fixed_points() {
        assert_eq!(Element::UnsignedInt.depth([0xff; 4], ScaleBias::NONE), 0xffff_fffe);
        assert_eq!(Element::Float.depth(1f32.to_le_bytes(), ScaleBias::NONE), 1 << 32);
        assert_eq!(Element::Float.depth(1f32.to_le_bytes(), ScaleBias { scale: 0.5, bias: 0.25 }), 3 << 30);
    }

    #[test]
    fn images_are_checked_in_the_measured_order() {
        let read = |size, format, kind| Image::new(size, format, kind, Direction::Read, Kind::Rgb).err();
        assert_eq!(read([-1, 1], 0x1900, 0), Some(GlError::InvalidEnum));
        assert_eq!(read([-1, 1], 0x1900, 0x1401), Some(GlError::InvalidValue));
        assert_eq!(read([1, 1], 0x1900, 0x1a00), Some(GlError::InvalidOperation));
        assert_eq!(read([1, 1], 0x1908, 0x1a00), Some(GlError::InvalidOperation));
        assert_eq!(read([1, 1], 0x1901, 0x1a00), None);
        assert_eq!(Image::new([1, 1], 0x1908, 0x1a00, Direction::Draw, Kind::Rgb), Err(GlError::InvalidEnum));
        let numbered = |format, kind| Image::new([1, 1], format, kind, Direction::Draw, Kind::Index).err();
        assert_eq!(numbered(0x1908, 0x1401), Some(GlError::InvalidOperation));
        assert_eq!(numbered(0x1908, 0x1a00), Some(GlError::InvalidOperation));
        assert_eq!([numbered(0x1900, 0x1401), numbered(0x1901, 0x1401), numbered(0x1902, 0x1406)], [None; 3]);
        assert_eq!(Image::new([1, 1], 0x1900, 0x1401, Direction::Draw, Kind::Rgb).map(|image| image.packing), Ok(Packing::Elements(Element::UnsignedByte)));
        assert_eq!(TypeName::ALL.iter().filter(|name| Packing::from(**name) == Packing::Bits).count(), 1);
    }

    #[test]
    fn rows_follow_the_store() {
        let image = Image { width: 3, height: 2, format: PixelFormat::Rgb, packing: Packing::Elements(Element::UnsignedByte) };
        let store = Store { skip_rows: 1, skip_pixels: 2, ..Store::START };
        let piece = image.piece(&store, 1, 1, 2);
        assert_eq!((piece.at, piece.len, piece.bit), (2 * 12 + 3 * 3, 6, 0));
        // 要素が境より大きければ、行は境に揃わない。
        let wide = Image { packing: Packing::Elements(Element::Short), ..image };
        assert_eq!([wide.unit(false), wide.unit(true)], [2, 6]);
        assert_eq!(wide.piece(&Store { alignment: Alignment::One, ..Store::START }, 1, 0, 1).at, 18);
        let bits = Image { width: 10, packing: Packing::Bits, format: PixelFormat::StencilIndex, height: 2 };
        let piece = bits.piece(&store, 0, 7, 3);
        assert_eq!(bits.unit(true), 1);
        assert_eq!((piece.at, piece.len, piece.bit), (4 + 1, 1, 1));
    }

    #[test]
    fn words_are_swapped() {
        let bytes = [1, 2, 3, 4, 5];
        assert_eq!(words(&bytes, Element::Short, false), [[1, 2, 0, 0], [3, 4, 0, 0]]);
        assert_eq!(words(&bytes, Element::Int, true), [[4, 3, 2, 1]]);
        let mut out = [0; 2];
        put_word(&mut out, [1, 2, 3, 4], true);
        assert_eq!(out, [2, 1]);
    }
}
