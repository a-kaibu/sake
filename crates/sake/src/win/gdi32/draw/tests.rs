//! 伸縮転送の境界と、行単位の処理を画素ごとの集約で確かめる試験。

use super::{Area, Depth, Format, Layout, Pattern, Pixels, Region, SRCCOPY, ScaledBlit, Surface, Target, scaled_pixel, scaled_span};
use crate::win::gdi32::Gdi;
use std::ops::Range;

#[test]
fn scaled_spans_cover_rounding_boundaries() {
    let spans = |src, dst, mode, other_unscaled| {
        (0..dst).map(|i| scaled_span(i, src, dst, mode, other_unscaled).unwrap()).collect::<Vec<_>>()
    };
    for mode in [1, 2] {
        assert_eq!(spans(5, 3, mode, true), [0..1, 1..3, 3..5]);
    }
    // kikizake scale-x/y。別の軸も伸縮するときは中央を選び、末尾の特例を使わない。
    assert_eq!(spans(3, 4, 3, true), [0..1, 1..2, 2..3, 2..3]);
    assert_eq!(spans(3, 4, 3, false), [0..1, 1..2, 1..2, 2..3]);
    assert_eq!(spans(4, 3, 3, true), [0..1, 1..2, 2..3]);
    assert_eq!(spans(4, 3, 3, false), [0..1, 2..3, 3..4]);
    assert_eq!(spans(4, 2, 4, true), [0..1, 3..4]);
    assert_eq!(scaled_span(0, 4, 1, 4, true), Ok(0..1));
    assert_eq!(spans(0, 2, 4, true), [0..1, -1..0]);
    assert!(scaled_span(1, i64::MAX, 2, 3, false).is_err());
}

// 行スライスや単一点の近道を使わず、各座標を一次元の添字に戻して畳む。
// 空の元画像でも HALFTONE の負の添字は拒み、非負の範囲外は黒を返す。
fn pointwise(job: &ScaledBlit<'_>, xs: Range<i64>, ys: Range<i64>) -> Option<u32> {
    let mut result = if job.mode == 1 { u32::MAX } else { 0 };
    for y in ys {
        for x in xs.clone() {
            let index = usize::try_from(y.checked_mul(job.sw)?.checked_add(x)?).ok()?;
            let value = job.pixels.get(index).copied().unwrap_or(0);
            result = if job.mode == 1 { result & value } else { result | value };
        }
    }
    Some(result)
}

/// 幅 `width`・高さ `height` のカラー装置ビットマップへの転送先。
fn device_target(width: i32, height: i32) -> Target {
    let gdi = Gdi::default();
    let bitmap = gdi.default_bitmap();
    let layout = Layout::new(width, height, Depth::Rgb32).unwrap();
    Target {
        dc: gdi.new_dc(Surface::Bitmap(bitmap), None).state,
        pixels: Pixels::Device { bitmap, layout, format: Format::Screen },
        clip: Region::rect(layout.bounds()),
    }
}

fn sizes(min: u32) -> impl Iterator<Item = (u32, u32)> {
    (min..=12).flat_map(move |w| (min..=12).map(move |h| (w, h)))
}

#[test]
fn scaled_pixels_match_pointwise_reduction() {
    let target = device_target(16, 20);
    for (sw, sh) in sizes(0) {
        let pixels: Vec<_> = (1..=sw.saturating_mul(sh)).map(|i| i.wrapping_mul(0x9e37_79b9)).collect();
        let (sw, sh) = (i64::from(sw), i64::from(sh));
        for (dw, dh) in sizes(1) {
            let area = Area { left: 3, top: 5, right: i64::from(dw).saturating_add(3), bottom: i64::from(dh).saturating_add(5) };
            for mode in 1..=4 {
                let job = ScaledBlit {
                    target: &target, area, pat: &Pattern::Solid(0), pixels: &pixels, sw, sh,
                    dw: i64::from(dw), dh: i64::from(dh), mode, code: SRCCOPY,
                };
                for y in 0..dh {
                    let ys = scaled_span(i64::from(y), sh, job.dh, mode, sw == job.dw).unwrap();
                    for x in 0..dw {
                        let xs = scaled_span(i64::from(x), sw, job.dw, mode, sh == job.dh).unwrap();
                        let actual = scaled_pixel(&job, x.saturating_add(3), y.saturating_add(5));
                        assert_eq!(actual.ok(), pointwise(&job, xs, ys.clone()), "{sw}x{sh} → {dw}x{dh} mode={mode} ({x},{y})");
                    }
                }
            }
        }
    }
}

/// 行ごとの写しは、全ての伸縮の方法と大きさで画素ごとの写像と同じ値になる。一画素に決まらない縮小だけを断る。等倍は転送元の行を
/// そのまま使い、拡大は転送元の行ごとに一度だけ組み立てる。
#[test]
fn scaled_rows_match_pointwise() {
    use super::rows::Rows;

    let target = device_target(120, 104);
    let small = sizes(1).flat_map(|(sw, sh)| [(sw, sh, sw, sh), (sw, sh, sh, sw), (sw, sh, 7, 5), (sw, sh, sw, 9), (sw, sh, 9, sh)]);
    for (sw, sh, dw, dh) in small.chain([(12, 10, 96, 80)]) {
        let pixels: Vec<_> = (1..=sw.saturating_mul(sh)).map(|i| i.wrapping_mul(0x9e37_79b9)).collect();
        let (sw, sh, dw, dh) = (i64::from(sw), i64::from(sh), i64::from(dw), i64::from(dh));
        for mode in 1..=4 {
            let area = Area::at(3, 4, dw, dh);
            let job = ScaledBlit { target: &target, area, pat: &Pattern::Solid(0), pixels: &pixels, sw, sh, dw, dh, mode, code: SRCCOPY };
            let one = |span: Range<i64>| span.start >= 0 && span.end - span.start == 1;
            for part in [area, Area { left: area.right - 1, top: area.top + dh / 2, ..area }] {
                let folds = (part.left..part.right).any(|x| !one(scaled_span(x - 3, sw, dw, mode, sh == dh).unwrap()))
                    || (part.top..part.bottom).any(|y| !one(scaled_span(y - 4, sh, dh, mode, sw == dw).unwrap()));
                let Some(rows) = Rows::scaled(&job, part) else {
                    assert!(folds, "{sw}x{sh} → {dw}x{dh} mode={mode}");
                    continue;
                };
                assert!(!folds);
                for (at, y) in (part.top..part.bottom).enumerate() {
                    let expected: Vec<_> = (part.left..part.right).map(|x| scaled_pixel(&job, u32::try_from(x).unwrap(), u32::try_from(y).unwrap()).unwrap()).collect();
                    assert_eq!(rows.row(at), Some(&expected[..]), "{sw}x{sh} → {dw}x{dh} mode={mode} {y}");
                }
                assert_eq!(rows.row(usize::try_from(part.bottom - part.top).unwrap()), None);
                if dw == sw {
                    assert_eq!(rows.built(), 0);
                } else if dw == 96 && part == area && mode != 4 {
                    assert_eq!(rows.built(), 960);
                }
            }
            assert!(Rows::scaled(&ScaledBlit { sh: sh + 1, ..job }, area).is_none(), "転送元の行が足りない");
            assert!(Rows::scaled(&job, Area { right: area.right + 1, ..area }).is_none(), "転送先の矩形の外");
        }
    }
}

/// 装置のビットマップの行ごとの書き込みは、画素ごとに置き換えたのと同じで、他の画素と、その上の 8 ビットの記録を変えない。断るときは何も変えない。
#[test]
fn replaced_rows_match_pointwise() {
    use super::rows::{Rows, replace_color_device};
    use super::{Rgb, from_raw};
    use crate::win::gdi32::{Bitmap, Device, Object};

    for (width, height) in [(1, 1), (7, 5), (9, 8)] {
        let layout = Layout::new(width, height, Depth::Rgb32).unwrap();
        let count = layout.width().saturating_mul(layout.height());
        let cells: Vec<Rgb> = (0..count).map(|at| from_raw(at.wrapping_mul(0x0123_4567), Depth::Rgb32, &[]).unwrap()).collect();
        let tops: Vec<_> = (0..count).map(|at| Some(at.to_le_bytes()[0])).collect();
        let device = Device { width: layout.width(), height: layout.height(), format: Format::Screen, pixels: cells.clone(), spare: crate::win::gdi32::Spare::Painted(tops.clone()) };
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
                    if area.contains(x, y) {
                        let from = usize::try_from((y - top) * (right - left) + x - left).unwrap();
                        assert_eq!((now.pixels[at], now.spare_of(at)), (from_raw(source[from], Depth::Rgb32, &[]).unwrap(), None));
                    } else {
                        assert_eq!((now.pixels[at], now.spare_of(at)), (cells[at], tops[at]));
                    }
                }
            }
        }
    }
    assert_eq!(super::rows::Rows::packed(&[1, 2, 3], 0).row(0), None);
}

/// 面の行の切れへの重ね書きは、両方にある列だけを変える。
#[test]
fn an_overlaid_row_changes_only_the_shared_columns() {
    for (left, len, from, width) in (0..6).flat_map(|left| (0..6).flat_map(move |len| (0..12).flat_map(move |from| (0..6).map(move |width| (left, len, from, width))))) {
        let row: Vec<u32> = (0..width).map(|at| 0x8000_0000 | at).collect();
        let mut line = vec![0x6c; len * 4];
        super::rows::overlay(line.as_chunks_mut::<4>().0, left, &row, from);
        for (at, quad) in line.as_chunks::<4>().0.iter().enumerate() {
            let source = (left + at).checked_sub(from).and_then(|at| row.get(at));
            assert_eq!(u32::from_le_bytes(*quad), source.copied().unwrap_or(0x6c6c_6c6c));
        }
    }
}

#[test]
fn color_device_fill_agrees_with_pointwise_patcopy_and_checks_the_whole_band() {
    use super::{PATCOPY, Rgb, fill_color_device, from_raw, rop3, to_raw};
    use crate::win::gdi32::{Bitmap, Device, Object};

    let mut gdi32 = Gdi::default();
    let mut seed = 0x4ace_513d_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed
    };
    for (width, height) in [(1, 1), (7, 5), (9, 8), (19, 13)] {
        let layout = Layout::new(width, -height, Depth::Rgb32).unwrap();
        let mut expected: Vec<_> = (0..layout.width().saturating_mul(layout.height()))
            .map(|_| from_raw(next(), Depth::Rgb32, &[]).unwrap()).collect();
        let device = Device { width: layout.width(), height: layout.height(), format: Format::Screen, pixels: expected.clone(), spare: crate::win::gdi32::Spare::Zero };
        let bitmap = gdi32.insert(Object::Bitmap(Bitmap::Device(device.clone()), None)).unwrap();
        let untouched = gdi32.insert(Object::Bitmap(Bitmap::Device(device.clone()), None)).unwrap();
        let pixels = Pixels::Device { bitmap, layout, format: Format::Screen };
        let coord = |x| i64::from(x % 31).saturating_sub(8);
        // 塗った後の上の 8 ビット。値の分かる塗りで 0 でない値を書くまでは全て 0 のまま。
        let mut tops = vec![Some(0u8); expected.len()];
        let mut painted = false;

        for round in 0..160 {
            let rect = if round % 8 == 0 {
                Area { left: i64::from(i32::MIN), top: 0, right: i64::from(i32::MAX), bottom: 1 }
            } else {
                Area::at(coord(next()), coord(next()), i64::from(next() % 24), i64::from(next() % 19))
            };
            // 別々の二枚の clip。中央の切り欠きと面の外は書き換えない。
            let clip = [
                Area::at(-2, -2, 7, 20),
                Area::at(6, 2, 20, 20),
            ];
            let raw = next();
            let color = from_raw(raw, Depth::Rgb32, &[]).unwrap();
            let top = (round % 3 != 0).then(|| raw.to_be_bytes()[0]);
            for part in clip.map(|area| area.intersect(layout.bounds()).intersect(rect)) {
                if !part.is_empty() {
                    fill_color_device(&mut gdi32, &pixels, bitmap, part, color, top).unwrap();
                    painted |= top.is_some_and(|top| top != 0);
                }
            }

            for (at, (old, old_top)) in expected.iter_mut().zip(&mut tops).enumerate() {
                let stride = usize::try_from(layout.width()).unwrap();
                let (x, y) = (i64::try_from(at % stride).unwrap(), i64::try_from(at / stride).unwrap());
                if rect.contains(x, y) && clip.iter().any(|r| r.contains(x, y)) {
                    if painted {
                        *old_top = top;
                    }
                    let prior = to_raw(*old, Depth::Rgb32, &[]).unwrap();
                    *old = from_raw(rop3(PATCOPY, raw, 0, prior), Depth::Rgb32, &[]).unwrap();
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
        assert!(fill_color_device(&mut gdi32, &pixels, bitmap, outside, color, Some(1)).is_err());
        assert_eq!(gdi32.device_mut(bitmap).unwrap().pixels, expected);
        let _ = expected.pop();
        let _ = gdi32.device_mut(bitmap).unwrap().pixels.pop();
        assert!(fill_color_device(&mut gdi32, &pixels, bitmap, layout.bounds(), color, Some(1)).is_err());
        assert_eq!(gdi32.device_mut(bitmap).unwrap().pixels, expected);
    }
}
