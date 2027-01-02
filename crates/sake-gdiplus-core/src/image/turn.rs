//! ゲストのメモリの長方形の画素を、色の並びを替えて写す。

use sake_gdiplus_rules::pixel::convert::{self, Way};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::{Chooser, Palette};
use sake_gdiplus_rules::pixel::plane::{Corner, Plane, Skipped, whole_bytes};
use sake_gdiplus_rules::pixel::spot::{pixel, set_pixel};
use sake_geom::{Point, Size};
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::image::sole::place;

/// 写す画素の片側。
#[derive(Debug)]
pub struct Side {
    /// 画素の並び方。
    pub plane: Plane,
    /// 左上の画素。
    pub corner: Point<u32>,
    /// 番号の色を決めるパレット。
    pub palette: Palette,
}

/// 左上 (x, y) の長方形の角。
const fn corner(Point { x, y }: Point<u32>) -> Corner {
    Corner(Point { x, y })
}

/// パレット `palette` の色の並び `from` の画素を、パレットの無い並び `to` で読めるか。
///
/// # 契約
/// - 後: [`convert::turned`] が読む変換を持てば真 @test(sake_gdiplus_core::image::calls::tests::lock::a_rectangle_is_turned_between_formats)
#[must_use]
pub fn reads_as(to: PixelFormat, from: (PixelFormat, &Palette)) -> bool {
    convert::turned(Way::Read, from, to, 0, |_| None).is_some()
}

/// `from` の画素を、幅と高さが `size` の長方形だけ `to` へ写す。
///
/// # 契約
/// - 拒む: 触れられなければ access violation
/// - 後: 変換できる並びの組なら写して真、できなければ何も写さずに偽。行の端のバイトの長方形の外の画素は、同じ並びをバイトの境から読むときは続きの画素を写し、他は変えない @test(sake_gdiplus_core::image::calls::tests::lock::a_rectangle_is_turned_between_formats)
pub fn turn_area(guest: &mut Guest<'_>, way: Way, (from, to): (&Side, &Side), Size { width, height }: Size<u32>) -> Result<bool, Halt> {
    let formats = (from.plane.format, to.plane.format);
    let mut chooser = Chooser::new(&to.palette, formats.1);
    if convert::turned(way, (formats.0, &from.palette), formats.1, 0, |color| chooser.nearest(color)).is_none() {
        return Ok(false);
    }
    let packed = formats.0.in_byte();
    let whole = way == Way::Read && formats.0 == formats.1 && corner(from.corner).on_byte(packed);
    let width = if whole { whole_bytes(width, packed) } else { width };
    for line in 0..height {
        let source = corner(from.corner).line(line);
        let target = corner(to.corner).line(line);
        let (_, skipped) = from.plane.byte_of(source);
        let (_, kept) = to.plane.byte_of(target);
        let (skipped, kept) = (Skipped(skipped), Skipped(kept));
        let read = guest.read_vec(place(&from.plane, source.x, source.y), from.plane.span(skipped.covering(width)))?;
        let mut row = vec![0; to.plane.span(kept.covering(width))];
        let address = place(&to.plane, target.x, target.y);
        if formats.1.bits() < 8 {
            guest.read_into(address, &mut row)?;
        }
        for index in 0..width {
            let value = pixel(formats.0, &read, skipped.at(index));
            if let Some(value) = value.and_then(|value| convert::turned(way, (formats.0, &from.palette), formats.1, value, |color| chooser.nearest(color))) {
                set_pixel(formats.1, &mut row, kept.at(index), value);
            }
        }
        guest.write(address, &row)?;
    }
    Ok(true)
}
