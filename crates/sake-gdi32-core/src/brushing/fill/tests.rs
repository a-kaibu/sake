//! 装置のビットマップの一色の塗りを、画素ごとの置き換えで確かめる。

use sake_raster::geom::{Point, Size};

use super::*;
use crate::canvas::fake::Fake;
use crate::state::{Device, Spare};
use crate::surface::{Depth, Layout, from_raw, to_raw};

/// 塗った画素と上の 8 ビットは画素ごとに PATCOPY で置き換えたのと同じで、他の画素と他のビットマップは変えない。帯が面の外なら何も
/// 変えない。
#[test]
fn color_device_fill_agrees_with_pointwise_patcopy_and_checks_the_whole_band() {
    let mut canvas = Fake::default();
    let mut handles = 0u32;
    let mut seed = 0x4ace_513d_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed
    };
    for (width, height) in [(1, 1), (7, 5), (9, 8), (19, 13)] {
        let layout = Layout::new(Size { width, height: -height }, Depth::Rgb32).unwrap();
        let mut expected: Vec<_> = (0..layout.width().saturating_mul(layout.height()))
            .map(|_| from_raw(next(), Depth::Rgb32, &[]).unwrap()).collect();
        let device = Device { width: layout.width(), height: layout.height(), format: Format::Screen, pixels: expected.clone(), spare: Spare::Zero };
        handles = handles.wrapping_add(1);
        let bitmap = Hgdi(handles);
        canvas.put(bitmap, Bitmap::Device(device.clone()));
        handles = handles.wrapping_add(1);
        let untouched = Hgdi(handles);
        canvas.put(untouched, Bitmap::Device(device.clone()));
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
                    fill_device(&mut canvas, &pixels, bitmap, part, color, top).unwrap();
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
            let now = canvas.device_mut(bitmap).unwrap();
            assert_eq!(now.pixels, expected);
            assert_eq!((0..tops.len()).map(|at| now.spare_of(at)).collect::<Vec<_>>(), tops);
            assert_eq!(canvas.bitmap(untouched), Some(&Bitmap::Device(device.clone())));
        }

        // 不正な行と、正しい範囲でも末尾の画素が無い帯は、前の画素も書き換えない。
        let color = Rgb { red: 0xF1, green: 0x92, blue: 0x63 };
        let outside = Area { left: 0, top: 0, right: 1, bottom: i64::MAX };
        assert!(fill_device(&mut canvas, &pixels, bitmap, outside, color, 1).is_err());
        assert_eq!(canvas.device_mut(bitmap).unwrap().pixels, expected);
        let _ = expected.pop();
        let _ = canvas.device_mut(bitmap).unwrap().pixels.pop();
        assert!(fill_device(&mut canvas, &pixels, bitmap, layout.bounds(), color, 1).is_err());
        assert_eq!(canvas.device_mut(bitmap).unwrap().pixels, expected);
    }
}
