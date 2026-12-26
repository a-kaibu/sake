//! ゲストのメモリの画像の Kani の証明: どの引数でも受け付け方が決めた通りで、行は重ならずに並ぶ。

use sake_geom::{Size, Span};
use crate::texture::upload::Elements;
use super::{Direction, Element, Image, Packing, PixelFormat, TypeName};
use crate::error::GlError;
use crate::format::Kind;
use crate::pixel::Store;

/// glReadPixels と glDrawPixels は、知っている並びと型と負でない大きさだけを、測った順の誤りで受け付ける。
#[kani::proof]
#[kani::unwind(14)]
fn gl_image_args() {
    let (size, format, kind): ([i32; 2], u32, u32) = kani::any();
    let colors = match kani::any::<u8>() % 3 {
        0 => Kind::Rgb,
        1 => Kind::Rgba,
        _ => Kind::Index,
    };
    let (index, stencil, bits) = (format == 0x1900, format == 0x1901, kind == 0x1a00);
    let known = (0x1900..=0x190a).contains(&format) || matches!(format, 0x80e0 | 0x80e1);
    let expected = |refused: Option<GlError>| match refused {
        _ if !known || !(bits || (0x1400..=0x1406).contains(&kind)) => Some(GlError::InvalidEnum),
        _ if size[0] < 0 || size[1] < 0 => Some(GlError::InvalidValue),
        refused => refused,
    };
    let reading = (index && colors != Kind::Index || bits && !index && !stencil).then_some(GlError::InvalidOperation);
    let depth = format == 0x1902;
    let colored = !index && !stencil && !depth;
    let drawing = if colored && colors == Kind::Index { Some(GlError::InvalidOperation) } else { (bits && !index && !stencil).then_some(GlError::InvalidEnum) };
    for (direction, refused) in [(Direction::Read, reading), (Direction::Draw, drawing)] {
        let [width, height] = size;
        match Image::new(Size { width, height }, Elements { format, kind }, direction, colors) {
            Err(error) => assert!(expected(refused) == Some(error)),
            Ok(image) => {
                assert!(expected(refused).is_none());
                assert!(i64::from(image.width) == i64::from(size[0]) && i64::from(image.height) == i64::from(size[1]));
                assert!(image.format.word() == format && TypeName::new(kind).map(Packing::from) == Some(image.packing));
            }
        }
    }
}

/// 行の幅に収まる列の続きは、どの行の飛ばし方と境でも、次の行の初めを越えない。
#[kani::proof]
#[kani::unwind(6)]
fn gl_image_rows() {
    let (width, first, count, skip): (u16, u16, u16, u8) = kani::any();
    kani::assume(u32::from(first) + u32::from(count) <= u32::from(width) && width < 1024);
    let packing = match kani::any::<u8>() % 4 {
        0 => Packing::Bits,
        1 => Packing::Elements(Element::UnsignedByte),
        2 => Packing::Elements(Element::Short),
        _ => Packing::Elements(Element::Float),
    };
    let format = match kani::any::<u8>() % 3 {
        0 => PixelFormat::ColorIndex,
        1 => PixelFormat::Rgb,
        _ => PixelFormat::Rgba,
    };
    kani::assume(packing != Packing::Bits || format == PixelFormat::ColorIndex);
    let store = Store { skip_rows: u32::from(skip % 3), ..Store::START };
    let image = Image { width: u32::from(width), height: 2, format, packing };
    let (row, start, next) = (image.piece(&store, 0, Span { start: u32::from(first), len: u32::from(count) }), image.piece(&store, 0, Span::default()), image.piece(&store, 1, Span::default()));
    assert!(start.at <= row.at && row.at + row.len <= next.at);
    assert!(row.bit < 8 && start.bit == 0 && (next.at - start.at) % 4 == 0);
}
