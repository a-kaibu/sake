//! 伸縮転送の境界と、行単位の処理を画素ごとの集約で確かめる試験。

use super::{Area, Depth, Format, Layout, Pattern, Pixels, Region, SRCCOPY, ScaledBlit, Surface, Target, scaled_pixel, scaled_span};
use crate::win::gdi::Gdi;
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

fn sizes(min: u32) -> impl Iterator<Item = (u32, u32)> {
    (min..=12).flat_map(move |w| (min..=12).map(move |h| (w, h)))
}

#[test]
fn scaled_pixels_match_pointwise_reduction() {
    let gdi = Gdi::default();
    let bitmap = gdi.default_bitmap();
    let layout = Layout::new(16, 20, Depth::Rgb32).unwrap();
    let target = Target {
        dc: gdi.new_dc(Surface::Bitmap(bitmap), None).state,
        pixels: Pixels::Device { bitmap, layout, format: Format::Screen },
        clip: Region::rect(layout.bounds()),
    };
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

#[test]
fn window_copy_rows_match_pointwise() {
    use super::scale_copy::CopyRows;

    let hwnd = super::Hwnd(1);
    let layout = Layout::new(120, -104, Depth::Rgb32).unwrap();
    let target = Target {
        dc: Gdi::default().new_dc(Surface::Window(hwnd), None).state,
        pixels: Pixels::Window { hwnd, layout },
        clip: Region::rect(layout.bounds()),
    };
    for (sw, sh, dw, dh) in [(3, 2, 4, 2), (2, 3, 2, 4), (3, 5, 7, 11), (12, 10, 96, 80), (1, 1, 1, 1)] {
        let pixels: Vec<_> = std::iter::successors(Some(0xf000_0102u32), |v| Some(v.wrapping_add(0x2e37_79b9)))
            .take(usize::try_from(sw * sh).unwrap())
            .collect();
        for mode in 0..=4 {
            let area = Area::at(3, 4, dw, dh);
            let job = ScaledBlit { target: &target, area, pat: &Pattern::Solid(0), pixels: &pixels, sw, sh, dw, dh, mode, code: SRCCOPY };
            let partial = Area {
                left: area.left.saturating_add(1).min(area.right.saturating_sub(1)),
                top: area.top.saturating_add(1).min(area.bottom.saturating_sub(1)),
                ..area
            };
            assert!(CopyRows::new(&ScaledBlit { code: super::PATCOPY, ..job }, area, layout).is_none());
            assert!(CopyRows::new(&ScaledBlit { dh: sh.saturating_sub(1), ..job }, area, layout).is_none());
            for part in [area, partial] {
                let plan = CopyRows::new(&job, part, layout).unwrap();
                let mut actual = vec![0x6c; usize::try_from(layout.bytes()).unwrap()];
                let mut expected = actual.clone();
                for y in u32::try_from(part.top).unwrap()..u32::try_from(part.bottom).unwrap() {
                    for x in u32::try_from(part.left).unwrap()..u32::try_from(part.right).unwrap() {
                        let pos = usize::try_from(y * layout.stride() + x * 4).unwrap();
                        let bytes = scaled_pixel(&job, x, y).unwrap().to_le_bytes();
                        expected.get_mut(pos..pos.saturating_add(4)).unwrap().copy_from_slice(&bytes);
                    }
                }
                assert!(plan.apply(&mut actual));
                assert_eq!(actual, expected);
                let mut short_surface = vec![17];
                assert!(!plan.apply(&mut short_surface));
                assert_eq!(short_surface, [17]);
                if dw == 96 && dh == 80 && area == part && mode != 4 {
                    assert_eq!(plan.work(), (176, 960));
                }
            }
        }
    }
}
