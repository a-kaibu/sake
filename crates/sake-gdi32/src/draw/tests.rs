//! 面への行ごとの書き込みと塗りを、画素ごとの置き換えで確かめる試験。

use sake_raster::geom::{Point, Size};
use super::{Area, Depth, Format, Layout, Pixels};
use crate::Gdi;

/// 装置のビットマップの行ごとの書き込みは、画素ごとに置き換えたのと同じで、上の 8 ビットも値の通りにし、他の画素を変えない。断るときは何も変えない。
#[test]
fn replaced_rows_match_pointwise() {
    use super::rows::replace_color_device;
    use sake_gdi32_core::rows::Rows;
    use super::{Rgb, from_raw};
    use crate::{Bitmap, Device, Object};

    for (width, height) in [(1, 1), (7, 5), (9, 8)] {
        let layout = Layout::new(Size { width, height }, Depth::Rgb32).unwrap();
        let count = layout.width().saturating_mul(layout.height());
        let cells: Vec<Rgb> = (0..count).map(|at| from_raw(at.wrapping_mul(0x0123_4567), Depth::Rgb32, &[]).unwrap()).collect();
        let tops: Vec<u8> = (0..count).map(|at| at.to_le_bytes()[0]).collect();
        let device = Device { width: layout.width(), height: layout.height(), format: Format::Screen, pixels: cells.clone(), spare: crate::Spare::Kept(tops.clone()) };
        let (w, h) = (i64::from(width), i64::from(height));
        for (left, right) in (0..w).flat_map(|left| (left + 1..=w).map(move |right| (left, right))) {
            for (top, bottom) in (0..h).flat_map(|top| (top + 1..=h).map(move |bottom| (top, bottom))) {
                let area = Area { left, top, right, bottom };
                let mut gdi = Gdi::default();
                let bitmap = gdi.insert(Object::Bitmap(Bitmap::Device(device.clone()), None)).unwrap();
                let pixels = Pixels::Device { bitmap, layout, format: Format::Screen };
                let columns = usize::try_from(right - left).unwrap();
                let source: Vec<u32> = (0..u32::try_from((right - left) * (bottom - top)).unwrap()).map(|at| at.wrapping_mul(0x9e37_79b9) ^ 0xff00_ff01).collect();
                let short = Rows::packed(&source[1..], columns);
                assert!(replace_color_device(&mut gdi, &pixels, bitmap, area, &short).is_err());
                let outside = Area { right: w + 1, ..area };
                assert!(replace_color_device(&mut gdi, &pixels, bitmap, outside, &Rows::packed(&source, columns)).is_err());
                assert_eq!(gdi.bitmap(bitmap), Some(&Bitmap::Device(device.clone())));
                replace_color_device(&mut gdi, &pixels, bitmap, area, &Rows::packed(&source, columns)).unwrap();
                let now = gdi.device_mut(bitmap).unwrap();
                for at in 0..cells.len() {
                    let (x, y) = (i64::try_from(at).unwrap() % w, i64::try_from(at).unwrap() / w);
                    if area.contains(Point { x, y }) {
                        let from = usize::try_from((y - top) * (right - left) + x - left).unwrap();
                        assert_eq!((now.pixels[at], now.spare_of(at)), (from_raw(source[from], Depth::Rgb32, &[]).unwrap(), source[from].to_be_bytes()[0]));
                    } else {
                        assert_eq!((now.pixels[at], now.spare_of(at)), (cells[at], tops[at]));
                    }
                }
            }
        }
    }
    }
