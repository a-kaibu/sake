//! ペンの線と、走査した区間の塗りの画素。

use proptest::prelude::*;
use crate::line::Drawn;
use sake_num::Clamped as _;
use sake_ordered::BTreeMap;
use sake_raster::gdi::figure::{Figure, Spot};
use sake_raster::gdi::map::{Mapping, Mode, Side, Tip};
use sake_raster::gdi::wide::{Diameter, Uncut};
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::*;
use crate::brushing::Inside;
use crate::canvas::fake::{Fake, dc};
use crate::canvas::target;
use crate::colorref::ColorRef;
use crate::dash::Phase;
use sake_geom::Size;
use crate::ink::{Inked, Stroke, rop2};
use crate::state::{Bitmap, Device, Format, Spare};
use crate::surface::{Area, Rgb};
use crate::tools::Pen;

const BITMAP: Hgdi = Hgdi(7);
const DC: Hgdi = Hgdi(8);
const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };
const RED: Rgb = Rgb { red: 0xFF, green: 0, blue: 0 };

fn pen(style: u32, width: i32) -> Pen {
    Pen::made(style, width, ColorRef::new(0x0000_00FF)).expect("測ったペン")
}

/// 黒い 8x8 の絵へ、ペン `pen` と単色の赤いブラシの DC で描いた結果と、描いた後の画素。
fn drawn<T>(pen: Pen, draw: impl FnOnce(&mut Board<'_, '_>) -> Result<T, Halt>) -> (Result<T, Halt>, Vec<Rgb>) {
    let mut canvas = Fake::default();
    let device = Device { width: 8, height: 8, format: Format::Screen, pixels: vec![BLACK; 64], spare: Spare::Zero };
    canvas.put(BITMAP, Bitmap::Device(device));
    canvas.put_pen(pen);
    canvas.put_brush(Brush::Solid(ColorRef::new(0x0000_00FF)));
    canvas.put_state(DC, dc(BITMAP));
    let found = target(&canvas, &dc(BITMAP)).expect("描ける DC");
    let mut memory = BTreeMap::new();
    let answer = draw(&mut Board { canvas: &mut canvas, guest: &mut Guest::sole(&mut memory), dc: DC, target: &found, lit: sake_ordered::BTreeSet::default() });
    let pixels = match canvas.bitmap(BITMAP) {
        Some(Bitmap::Device(device)) => device.pixels.clone(),
        Some(Bitmap::Default | Bitmap::Dib(_) | Bitmap::Artwork(_)) | None => Vec::new(),
    };
    (answer, pixels)
}

/// `lit` の画素だけが赤い 8x8 の絵。
fn picture(lit: impl Fn(i64, i64) -> bool) -> Vec<Rgb> {
    (0..64i64).map(|at| if lit(at % 8, at / 8) { RED } else { BLACK }).collect()
}

fn square(left: i64, top: i64, right: i64, bottom: i64) -> Figure {
    let spots: [Spot; 4] = [(left, top), (right, top), (right, bottom), (left, bottom)].map(|(x, y)| (x.saturating_mul(16), y.saturating_mul(16)));
    Figure::polyline(&spots, true).expect("四つの点")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_pixel_is_painted_only_inside_the_surface(x in -3i64..11, y in -3i64..11) {
        let (answer, found) = drawn(pen(0, 1), |board| board.paint_pixel((x, y), 0x00FF_0000));
        prop_assert_eq!(answer, Ok(()));
        prop_assert_eq!(found, picture(|px, py| (px, py) == (x, y)));
    }

    #[test]
    fn a_solid_pen_lights_every_spot_and_a_null_pen_none(row in 0i64..8, width in 0u32..8, null in any::<bool>()) {
        let spots = Drawn { count: u64::from(width), seen: (0..width).map(|x| (u64::from(x), (i64::from(x), row))).collect() };
        let (answer, found) = drawn(pen(if null { 5 } else { 0 }, 1), |board| {
            let drawing = pen_draw(board.canvas, board.dc, board.target)?;
            board.stroke(&drawing, Phase::Onward, &spots)?;
            Ok((drawing.null(), drawing.cosmetic(), drawing.thin_solid()))
        });
        prop_assert_eq!(answer, Ok((null, true, !null)));
        prop_assert_eq!(found, picture(|x, y| !null && y == row && x < i64::from(width)));
    }

    #[test]
    fn halved_differs_from_rop2_only_for_not_copy_on_16_bits(x in any::<u32>(), pen_value in any::<u32>(), below in any::<u32>()) {
        let ink = Inked { pen: pen_value, below };
        let (answer, _) = drawn(pen(0, 1), |board| Ok(halved(board.target, x, ink)));
        // 32 ビットの面では、どの列も ROP2 の値。
        prop_assert_eq!(answer, Ok(rop2(13, ink)));
    }

    #[test]
    fn rows_are_filled_where_they_say(top in 0i64..8, left in 0i64..8, length in 0i64..8) {
        let right = left.saturating_add(length).min(8);
        let rows = vec![(top, vec![(left, right)])];
        let pat = Inside::pen(0x00FF_0000);
        let (answer, found) = drawn(pen(0, 1), |board| board.fill_rows(&rows, &pat, Mixing::Alone));
        prop_assert_eq!(answer, Ok(()));
        prop_assert_eq!(&found, &picture(|x, y| y == top && x >= left && x < right));
        let area = Area { left, top, right, bottom: top.saturating_add(1) };
        let (answer, again) = drawn(pen(0, 1), |board| board.fill_scanned(area, &pat, Mixing::Together));
        prop_assert_eq!(answer, Ok(()));
        prop_assert_eq!(found, again);
    }

    #[test]
    fn a_square_is_traced_and_enclosed(left in 0i64..3, top in 0i64..3, size in 2i64..5) {
        let (right, bottom) = (left.saturating_add(size), top.saturating_add(size));
        let figure = square(left, top, right, bottom);
        let edge = |x: i64, y: i64| x >= left && x <= right && y >= top && y <= bottom && (x == left || x == right || y == top || y == bottom);
        let (answer, traced) = drawn(pen(0, 1), |board| {
            let tracer = pen_frame(board.canvas, board.dc, board.target)?.ok_or(broken("ペン"))?;
            board.trace(&tracer, Phase::Framed, std::slice::from_ref(&figure))
        });
        prop_assert_eq!(answer, Ok(()));
        prop_assert_eq!(traced, picture(edge));
        let (answer, filled) = drawn(pen(5, 1), |board| {
            let tracer = shape_frame(board.canvas, board.dc, board.target)?;
            let inside = inside_rows(board.target, &figure);
            board.enclose(tracer.as_ref(), Phase::Framed, std::slice::from_ref(&figure), &inside)
        });
        prop_assert_eq!(answer, Ok(()));
        prop_assert_eq!(filled, picture(|x, y| x >= left && x < right && y >= top && y < bottom));
    }

    #[test]
    fn a_wide_pen_has_a_nib_and_a_wide_inside_frame_is_refused_for_shapes(width in 2i32..6) {
        let (answer, _) = drawn(pen(6, width), |board| {
            let drawing = pen_draw(board.canvas, board.dc, board.target)?;
            let tip = nib(board.target, &drawing)?.is_some();
            let same = geometric_nib(&board.target.dc, Stroke { style: drawing.style, width: drawing.width, user: drawing.user }).is_ok();
            Ok((tip, same, shape_frame(board.canvas, board.dc, board.target).is_err()))
        });
        prop_assert_eq!(answer, Ok((true, true, true)));
        let area = Area { left: 0, top: 0, right: 8, bottom: 8 };
        let (answer, found) = drawn(pen(6, width), |board| {
            let drawing = pen_draw(board.canvas, board.dc, board.target)?;
            board.insideframe_rectangle(area, &drawing)
        });
        prop_assert_eq!(answer, Ok(()));
        prop_assert_eq!(found, picture(|_, _| true));
    }

    #[test]
    fn every_uncut_reason_has_its_own_case(first in any::<bool>()) {
        let why = if first { Uncut::TooMany } else { Uncut::Undecided };
        prop_assert_eq!(uncut_case(why) == uncut_case(Uncut::TooMany), first);
    }
}

proptest! {
    /// 伸縮する写像の先は、平行移動だけの写像と太さ 0 のペンには無く、整数倍の拡大なら丸い端の CreatePen と幾何のペンで同じ。
    #[test]
    fn mapped_tips_are_decided_only_under_stretching(width in 1u32..100, times in 2i32..8, style in 0u32..8) {
        let mut map = Mapping::INITIAL;
        prop_assert_eq!(mapped_tip(&map, Shaped { style, width, ext: false }), None);
        map.set_mode(Mode::Anisotropic, Size { width: 1024, height: 768 });
        let window = map.set_extent(Side::Window, Size { width: 1, height: 1 }).is_ok();
        let viewport = map.set_extent(Side::Viewport, Size { width: times, height: times }).is_ok();
        prop_assert!(window && viewport);
        let wide = width.saturating_mul(u32::clamped(times));
        prop_assert_eq!(mapped_tip(&map, Shaped { style, width, ext: false }), Some(Tip::Width(wide)));
        prop_assert_eq!(mapped_tip(&map, Shaped { style, width: 0, ext: false }), None);
        let geometric = Shaped { style: 0x0001_0000, width, ext: true };
        prop_assert_eq!(mapped_tip(&map, geometric), Some(Tip::Width(wide)));
        prop_assert_eq!(mapped_tip(&map, Shaped { style: 0x0001_0100, width, ext: true }), None);
    }
}

proptest! {
    /// 横を伸ばさない写像では、太さ 1 の CreatePen は縦の伸びに依らず画素の線。他の太さは [`mapped_tip`] と同じ。
    #[test]
    fn a_one_wide_pen_stays_cosmetic_unless_stretched_across(down in 1i32..9, across in 1i32..9, width in 0u32..9) {
        let mut map = Mapping::INITIAL;
        map.set_mode(Mode::Anisotropic, Size { width: 1024, height: 768 });
        let window = map.set_extent(Side::Window, Size { width: 4, height: 4 }).is_ok();
        let viewport = map.set_extent(Side::Viewport, Size { width: across, height: down }).is_ok();
        prop_assert!(window && viewport);
        let pen = Shaped { style: 0, width, ext: false };
        let found = line_tip(&map, pen);
        if width == 1 && !map.stretches_across() {
            prop_assert_eq!(found, None);
        } else {
            prop_assert_eq!(found, mapped_tip(&map, pen));
        }
    }
}

proptest! {
    /// 丸い図形を内へ寄せる直径は、太い PS_INSIDEFRAME のペンだけが持ち、測った直径 (縦横が同じ偶数) をそのまま返して他は断る。
    #[test]
    fn only_a_wide_inside_frame_pen_has_an_inside_diameter(style in 0u32..7, width in 1u32..6, spread in proptest::option::of((1u32..48, 1u32..48))) {
        let spread = spread.map(|(across, down)| Diameter { across, down });
        let pen = PenDraw { style, width, spread, ..PenDraw::ABSENT };
        prop_assert_eq!(pen.frames_inside(), width > 1 && style == 6);
        let found = inside_diameter(Some(&pen));
        match (width > 1 && style == 6, spread) {
            (true, Some(diameter)) if diameter.across >= 24 && diameter.down >= 24 => prop_assert!(matches!(found, Ok(Some(given)) if given == diameter)),
            (true, Some(diameter)) if diameter.across < 24 && diameter.down < 24 => prop_assert!(matches!(found, Ok(None))),
            (true, _) => prop_assert!(found.is_err()),
            (false, _) => prop_assert!(matches!(found, Ok(None))),
        }
        prop_assert!(matches!(inside_diameter(None), Ok(None)));
    }

    #[test]
    fn an_unstretched_pen_keeps_its_width(style in 0u32..7, width in 0u32..64, ext in any::<bool>()) {
        let shape = PenDraw::shaped(&Mapping::INITIAL, super::Shaped { style, width, ext }, sake_raster::gdi::styled::UserRuns::NONE);
        prop_assert_eq!((shape.width, shape.tip), (width, None));
        prop_assert_eq!(shape.spread, Some(Diameter { across: width.wrapping_mul(16), down: width.wrapping_mul(16) }));
    }
}
