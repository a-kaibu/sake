//! 転送元の画素を読むことと、白黒と色の組を決めること。

use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{Conversion, Mix, Placing, broken, refused};
use crate::brushing::ink;
use crate::canvas::{Canvas, Pixels, Target, band_of, read};
use crate::cases::Gdi32Case;
use crate::colorref::ColorRef;
use crate::state::{Bitmap, Format};
use crate::surface::{Area, to_raw};
use crate::transfer::{Grid, cells};

/// 転送元 `source` から転送先 `target` への転送の、白黒と色の組。
///
/// 白黒から色は転送先の DC の文字と背景の色、色から白黒は転送元の DC の背景の色を、色の面の形式の値 (色表なら最も近い番号) にする。
///
/// # Errors
///
/// 白黒と色の間の転送で、使う色が [`ink`] の拒む色か、色表が空の DIB。
pub fn mix_of(canvas: &dyn Canvas, source: &Target, target: &Target) -> Result<Mix, Halt> {
    let mono = |pixels: &Pixels| matches!(pixels, Pixels::Device { format: Format::Mono, .. });
    let (from, to) = (mono(&source.pixels), mono(&target.pixels));
    if from == to {
        return Ok(Mix::Same);
    }
    let colored = if from { target } else { source };
    let value = |color: ColorRef| {
        let color = ink(canvas, colored, color)?;
        to_raw(color, colored.pixels.layout().depth(), colored.pixels.palette()).ok_or(refused(Gdi32Case::DibEmptyColorTable))
    };
    let back = value(colored.dc.attributes.background())?;
    if !from {
        return Ok(Mix::Matched(back));
    }
    Ok(Mix::Painted { text: value(target.dc.attributes.text())?, back })
}

/// 転送元の矩形 `from` の画素を、行の順に転送先 `dest` の形式の生の値にする。
///
/// # Errors
///
/// 面の外の矩形、読めない帯、[`Conversion::mixed`] の誤り。
pub fn source_pixels(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, source: &Pixels, from: Area, to: (&Pixels, Mix, Placing)) -> Result<Vec<u32>, Halt> {
    source_pixels_into(canvas, guest, source, from, to, Vec::new())
}

/// [`source_pixels`] と同じ画素を、前の転送で使った置き場 `pixels` (中身は捨てる) に置いて返す。
///
/// # Errors
///
/// [`source_pixels`] の誤り。
pub fn source_pixels_into(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, source: &Pixels, from: Area, (dest, mix, placing): (&Pixels, Mix, Placing), mut pixels: Vec<u32>) -> Result<Vec<u32>, Halt> {
    let band = band_of(source, from)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| broken("面の外の画素"));
    let (left, right) = (coord(from.left)?, coord(from.right)?);
    let mut conversion = Conversion::new(source, dest, placing);
    let mut row = Vec::new();
    let count = usize::try_from(cells(from)).map_err(|_| broken("面の外の画素"))?;
    pixels.clear();
    pixels.reserve(count);
    if let Pixels::Device { bitmap, layout, .. } = source {
        // 装置のビットマップは画素の色の並びなので、帯のバイトにせずに直に読む。
        let Some(Bitmap::Device(device)) = canvas.bitmap(*bitmap) else { return Err(broken("装置のビットマップが無い")) };
        let width = usize::try_from(layout.width()).map_err(|_| broken("面の幅"))?;
        let index = |value: u32| usize::try_from(value).map_err(|_| broken("面の外の画素"));
        for y in coord(from.top)?..coord(from.bottom)? {
            let run = Grid(width).cells(index(y)?, index(left)?..index(right)?);
            let outside = || broken("装置のビットマップの外の帯");
            if conversion.keeps(mix) {
                device.raws(run, &mut pixels).ok_or(outside())?;
                continue;
            }
            row.clear();
            device.raws(run, &mut row).ok_or(outside())?;
            conversion.mixed(mix, &row, &mut pixels)?;
        }
        return Ok(pixels);
    }
    let bytes = read(canvas, guest, source, band)?;
    let same = conversion.keeps(mix);
    for y in coord(from.top)?..coord(from.bottom)? {
        if same {
            band.append_row(&bytes, y, left..right, &mut pixels).ok_or(broken("帯の外の画素"))?;
            continue;
        }
        band.read_row(&bytes, y, left..right, &mut row).ok_or(broken("帯の外の画素"))?;
        conversion.mixed(mix, &row, &mut pixels)?;
    }
    Ok(pixels)
}
