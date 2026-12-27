//! 転送の画素: 行の書き込みは画素ごとの置き換えと、ROP の転送は画素ごとの ROP と同じ。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::gdi::gradient::Corner;
use sake_raster::geom::Size;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::*;
use crate::canvas::fake::{Fake, dc};
use crate::canvas::target;
use crate::dc::Hgdi;
use crate::state::{Bitmap, Device, Format, Spare};
use crate::surface::{Depth, Layout, Rgb, from_raw};

const SOURCE: Hgdi = Hgdi(7);
const TARGET: Hgdi = Hgdi(8);
const SIDE: u32 = 6;

fn rgb(raw: u32) -> Rgb {
    let [blue, green, red, _] = raw.to_le_bytes();
    Rgb { red, green, blue }
}

fn value(at: u32, seed: u32) -> u32 {
    at.wrapping_add(seed).wrapping_mul(0x9E37_79B9) & 0x00FF_FFFF
}

/// `seed` の画素の 6x6 の装置のビットマップ。
fn device(seed: u32) -> Device {
    let pixels = (0..SIDE.wrapping_mul(SIDE)).map(|at| rgb(value(at, seed))).collect();
    Device { width: SIDE, height: SIDE, format: Format::Screen, pixels, spare: Spare::Zero }
}

fn canvas(source: u32, under: u32) -> Fake {
    let mut canvas = Fake::default();
    canvas.put(SOURCE, Bitmap::Device(device(source)));
    canvas.put(TARGET, Bitmap::Device(device(under)));
    canvas
}

fn run<T>(canvas: &mut Fake, draw: impl FnOnce(&mut Fake, &mut Guest<'_>) -> Result<T, Halt>) -> Result<T, Halt> {
    let mut memory = BTreeMap::new();
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    draw(canvas, &mut Guest::new(&mut memory, process))
}

fn colors(canvas: &Fake, bitmap: Hgdi) -> Vec<Rgb> {
    match canvas.bitmap(bitmap) {
        Some(Bitmap::Device(device)) => device.pixels.clone(),
        Some(Bitmap::Default | Bitmap::Dib(_) | Bitmap::Artwork(_)) | None => Vec::new(),
    }
}

/// 一辺 6 の中の空でない区間。
fn span() -> impl Strategy<Value = (i64, i64)> {
    (0i64..6).prop_flat_map(|start| (Just(start), start.saturating_add(1)..=6))
}

/// `area` の画素だけを `pixel(x, y, 前の値)` にした絵。
fn expected(area: Area, under: u32, pixel: impl Fn(i64, i64, u32) -> u32) -> Vec<Rgb> {
    (0..SIDE.wrapping_mul(SIDE))
        .map(|at| {
            let (x, y) = (i64::from(at % SIDE), i64::from(at / SIDE));
            let old = value(at, under);
            rgb(if area.contains(sake_raster::geom::Point { x, y }) { pixel(x, y, old) } else { old })
        })
        .collect()
}

/// 絵の (x, y) の値。
fn at(x: i64, y: i64, seed: u32) -> u32 {
    u32::try_from(y.saturating_mul(6).saturating_add(x)).map_or(0, |index| value(index, seed))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn rows_replace_only_their_pixels((left, right) in span(), (top, bottom) in span(), under in any::<u32>(), seed in any::<u32>()) {
        let area = Area { left, top, right, bottom };
        let columns = usize::try_from(right.saturating_sub(left)).expect("幅");
        let count = u32::try_from(right.saturating_sub(left).saturating_mul(bottom.saturating_sub(top))).expect("数");
        let source: Vec<u32> = (0..count).map(|index| value(index, seed)).collect();
        let layout = Layout::new(Size { width: 6, height: 6 }, Depth::Rgb32).expect("並び");
        let pixels = Pixels::Device { bitmap: TARGET, layout, format: Format::Screen };
        let pick = |x: i64, y: i64, _| {
            let index = y.saturating_sub(top).saturating_mul(right.saturating_sub(left)).saturating_add(x.saturating_sub(left));
            usize::try_from(index).ok().and_then(|index| source.get(index).copied()).unwrap_or(0)
        };
        let mut direct = canvas(0, under);
        prop_assert_eq!(replace_color_device(&mut direct, &pixels, TARGET, area, &Rows::packed(&source, columns)), Ok(()));
        prop_assert_eq!(colors(&direct, TARGET), expected(area, under, pick));
        let mut through = canvas(0, under);
        let painted = run(&mut through, |canvas, guest| replace(canvas, guest, &pixels, area, &Rows::packed(&source, columns)));
        prop_assert_eq!(painted, Ok(u64::from(count)));
        prop_assert_eq!(colors(&through, TARGET), colors(&direct, TARGET));
        let short = run(&mut through, |canvas, guest| replace(canvas, guest, &pixels, area, &Rows::packed(source.get(1..).unwrap_or(&[]), columns)));
        prop_assert!(short.is_err());
    }

    #[test]
    fn a_blit_applies_the_rop_to_each_pixel((left, right) in span(), (top, bottom) in span(), seed in any::<u32>(), under in any::<u32>(), dx in -2i64..3, copy in any::<bool>()) {
        let area = Area { left, top, right, bottom };
        // SRCCOPY と SRCINVERT。
        let code = if copy { SRCCOPY } else { 0x66 };
        let mut canvas = canvas(seed, under);
        let from = target(&canvas, &dc(SOURCE)).expect("描ける DC");
        let to = target(&canvas, &dc(TARGET)).expect("描ける DC");
        let source = Source { pixels: &from.pixels, mix: Mix::Same, shift: (dx, 0) };
        let copied = run(&mut canvas, |canvas, guest| blit(canvas, guest, &to, area, source, (code, &Pattern::Solid(0))));
        let drawn = Area { left: left.max(dx.saturating_neg()), top, right: right.min(6i64.saturating_sub(dx)), bottom };
        let pick = |x: i64, y: i64, old: u32| {
            let source = at(x.saturating_add(dx), y, seed);
            if copy { source } else { source ^ old }
        };
        prop_assert!(copied.is_ok());
        prop_assert_eq!(colors(&canvas, TARGET), expected(drawn, under, pick));
    }

    #[test]
    fn source_pixels_read_back_the_bitmap((left, right) in span(), (top, bottom) in span(), seed in any::<u32>()) {
        let area = Area { left, top, right, bottom };
        let mut canvas = canvas(seed, 0);
        let from = target(&canvas, &dc(SOURCE)).expect("描ける DC");
        let want: Vec<u32> = (top..bottom).flat_map(|y| (left..right).map(move |x| at(x, y, seed))).collect();
        let read = run(&mut canvas, |canvas, guest| source_pixels(canvas, guest, &from.pixels, area, (&from.pixels, Mix::Same, Placing::Copied)));
        prop_assert_eq!(read, Ok(want.clone()));
        let parts = run(&mut canvas, |canvas, guest| read_parts(canvas, guest, &from, area, Source { pixels: &from.pixels, mix: Mix::Same, shift: (0, 0) }));
        prop_assert_eq!(parts, Ok(vec![(area, want)]));
        prop_assert_eq!(mix_of(&canvas, &from, &from), Ok(Mix::Same));
    }

    #[test]
    fn a_conversion_between_equal_formats_keeps_raw_values(raws in proptest::collection::vec(any::<u32>(), 0..8), back in any::<u32>()) {
        let layout = Layout::new(Size { width: 6, height: 6 }, Depth::Rgb32).expect("並び");
        let pixels = Pixels::Device { bitmap: TARGET, layout, format: Format::Screen };
        let mut conversion = Conversion::new(&pixels, &pixels, Placing::of_scaled(false));
        prop_assert!(conversion.keeps(Mix::Same));
        prop_assert!(!conversion.keeps(Mix::Matched(back)));
        let mut out = Vec::new();
        prop_assert_eq!(conversion.row(&raws, &mut out), Ok(()));
        prop_assert_eq!(&out, &raws);
        let mut mixed = Vec::new();
        prop_assert_eq!(conversion.mixed(Mix::Matched(back), &raws, &mut mixed), Ok(()));
        prop_assert_eq!(mixed, raws.iter().map(|raw| Mix::Matched(back).apply(*raw)).collect::<Vec<_>>());
    }

    #[test]
    fn a_memory_conversion_to_16_bits_goes_through_the_color(raws in proptest::collection::vec(any::<u32>(), 1..8), stretched in any::<bool>()) {
        let placing = if stretched { Placing::Stretched } else { Placing::Copied };
        let mut conversion = Conversion::of_memory((Depth::Rgb32, &[]), (Depth::Rgb555, &[]), placing);
        let mut out = Vec::new();
        // 覚えた値を使う二度目も同じ。
        prop_assert_eq!(conversion.row(&raws, &mut out), Ok(()));
        prop_assert_eq!(conversion.row(&raws, &mut out), Ok(()));
        let want: Vec<u32> = raws.iter().map(|raw| {
            let color = from_raw(*raw, Depth::Rgb32, &[]).expect("直の色");
            crate::surface::to_raw(color, Depth::Rgb555, &[]).expect("16 ビットの値")
        }).collect();
        prop_assert_eq!(out, [want.clone(), want].concat());
    }
}

fn corner(x: i32, y: i32, red: u16) -> Corner {
    Corner { x, y, color: [0, 0, red, 0] }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_flat_gradient_fills_its_rectangle((left, right) in span(), (top, bottom) in span(), under in any::<u32>(), vertical in any::<bool>()) {
        let small = |value: i64| i32::try_from(value).expect("小さい座標");
        let area = Area { left, top, right, bottom };
        let corners = vec![corner(small(left), small(top), 0xFF00), corner(small(right), small(bottom), 0xFF00)];
        let figures = Figures::Rectangles { pairs: vec![[0, 1], [0, 2]], vertical };
        let mut canvas = canvas(0, under);
        let to = target(&canvas, &dc(TARGET)).expect("描ける DC");
        let clip = to.clip.intersect(area);
        let gradient = Gradient { corners, figures, extent: area, halftone_palette: false };
        let drawn = run(&mut canvas, |canvas, guest| gradient.draw(canvas, guest, &to, &clip, area));
        prop_assert_eq!(drawn, Ok(true));
        prop_assert_eq!(colors(&canvas, TARGET), expected(area, under, |_, _, _| 0x00FF_0000));
    }

    #[test]
    fn a_flat_triangle_paints_only_its_color(size in 2i32..6, under in any::<u32>()) {
        let corners = vec![corner(0, 0, 0xFF00), corner(size, 0, 0xFF00), corner(0, size, 0xFF00)];
        let area = Area { left: 0, top: 0, right: size.into(), bottom: size.into() };
        let mut canvas = canvas(0, under);
        let to = target(&canvas, &dc(TARGET)).expect("描ける DC");
        let gradient = Gradient { corners, figures: Figures::Triangles(vec![[0, 1, 2]]), extent: area, halftone_palette: false };
        let drawn = run(&mut canvas, |canvas, guest| gradient.draw(canvas, guest, &to, &to.clip.intersect(area), area));
        prop_assert_eq!(drawn, Ok(true));
        let before = expected(area, under, |_, _, old| old);
        let after = colors(&canvas, TARGET);
        prop_assert!(after.iter().zip(&before).all(|(now, old)| now == old || *now == rgb(0x00FF_0000)));
        prop_assert_eq!(after.first().copied(), Some(rgb(0x00FF_0000)));
    }
}

mod dib;
mod shaped;
