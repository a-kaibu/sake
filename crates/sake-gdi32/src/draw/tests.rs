//! 面への行ごとの書き込みと塗りを、画素ごとの置き換えで確かめる試験。

use sake_raster::geom::{Point, Size};
use crate::surface::Operands;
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

#[test]
fn color_device_fill_agrees_with_pointwise_patcopy_and_checks_the_whole_band() {
    use super::{PATCOPY, Rgb, fill_color_device, from_raw, rop3, to_raw};
    use crate::{Bitmap, Device, Object};

    let mut gdi32 = Gdi::default();
    let mut seed = 0x4ace_513d_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed
    };
    for (width, height) in [(1, 1), (7, 5), (9, 8), (19, 13)] {
        let layout = Layout::new(Size { width, height: -height }, Depth::Rgb32).unwrap();
        let mut expected: Vec<_> = (0..layout.width().saturating_mul(layout.height()))
            .map(|_| from_raw(next(), Depth::Rgb32, &[]).unwrap()).collect();
        let device = Device { width: layout.width(), height: layout.height(), format: Format::Screen, pixels: expected.clone(), spare: crate::Spare::Zero };
        let bitmap = gdi32.insert(Object::Bitmap(Bitmap::Device(device.clone()), None)).unwrap();
        let untouched = gdi32.insert(Object::Bitmap(Bitmap::Device(device.clone()), None)).unwrap();
        let pixels = Pixels::Device { bitmap, layout, format: Format::Screen };
        let coord = |x| i64::from(x % 31).saturating_sub(8);
        // 塗った後の上の 8 ビット。
        let mut tops = vec![0u8; expected.len()];

        for round in 0..160 {
            let rect = if round % 8 == 0 {
                Area { left: i64::from(i32::MIN), top: 0, right: i64::from(i32::MAX), bottom: 1 }
            } else {
                Area::at(Point { x: coord(next()), y: coord(next()) }, Size { width: i64::from(next() % 24), height: i64::from(next() % 19) })
            };
            // 別々の二枚の clip。中央の切り欠きと面の外は書き換えない。
            let clip = [
                Area::at(Point { x: -2, y: -2 }, Size { width: 7, height: 20 }),
                Area::at(Point { x: 6, y: 2 }, Size { width: 20, height: 20 }),
            ];
            let raw = next();
            let color = from_raw(raw, Depth::Rgb32, &[]).unwrap();
            let top = if round % 3 == 0 { 0 } else { raw.to_be_bytes()[0] };
            for part in clip.map(|area| area.intersect(layout.bounds()).intersect(rect)) {
                if !part.is_empty() {
                    fill_color_device(&mut gdi32, &pixels, bitmap, part, color, top).unwrap();
                }
            }

            for (at, (old, old_top)) in expected.iter_mut().zip(&mut tops).enumerate() {
                let stride = usize::try_from(layout.width()).unwrap();
                let (x, y) = (i64::try_from(at % stride).unwrap(), i64::try_from(at / stride).unwrap());
                if rect.contains(Point { x, y }) && clip.iter().any(|r| r.contains(Point { x, y })) {
                    *old_top = top;
                    let prior = to_raw(*old, Depth::Rgb32, &[]).unwrap();
                    *old = from_raw(rop3(PATCOPY, Operands { pattern: raw, source: 0, destination: prior }), Depth::Rgb32, &[]).unwrap();
                }
            }
            let now = gdi32.device_mut(bitmap).unwrap();
            assert_eq!(now.pixels, expected);
            assert_eq!((0..tops.len()).map(|at| now.spare_of(at)).collect::<Vec<_>>(), tops);
            assert_eq!(gdi32.bitmap(untouched), Some(&Bitmap::Device(device.clone())));
        }

        // 不正な行と、正しい範囲でも末尾の画素が無い帯は、前の画素も書き換えない。
        let color = Rgb { red: 0xF1, green: 0x92, blue: 0x63 };
        let outside = Area { left: 0, top: 0, right: 1, bottom: i64::MAX };
        assert!(fill_color_device(&mut gdi32, &pixels, bitmap, outside, color, 1).is_err());
        assert_eq!(gdi32.device_mut(bitmap).unwrap().pixels, expected);
        let _ = expected.pop();
        let _ = gdi32.device_mut(bitmap).unwrap().pixels.pop();
        assert!(fill_color_device(&mut gdi32, &pixels, bitmap, layout.bounds(), color, 1).is_err());
        assert_eq!(gdi32.device_mut(bitmap).unwrap().pixels, expected);
    }
}
