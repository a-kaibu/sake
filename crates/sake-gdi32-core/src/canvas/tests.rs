//! 描く先の置き場所と領域、帯の書いた画素が読み返せること。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::fake::Fake;
use super::*;
use crate::cases::Gdi32Case;
use crate::dash::ChosenPen;
use crate::dc::Attributes;
use crate::state::{ChosenFont, Format, Made, Spare, Surface};
use crate::surface::{Area, Depth, Layout, Region, Rgb};
use crate::state::{DcState, Narrowing};
use crate::windowed::Reach;
use sake_geom::Rect;
use sake_winapi::args::Hwnd;

const BITMAP: Hgdi = Hgdi(7);
const STANDARD: Hgdi = Hgdi(8);
const BITS: u32 = 0x1000;

fn one(bitmap: Bitmap) -> Fake {
    let mut canvas = Fake::default();
    canvas.put(BITMAP, bitmap);
    canvas
}

fn device(width: u32, height: u32) -> Fake {
    let black = Rgb { red: 0, green: 0, blue: 0 };
    let pixels = vec![black; usize::try_from(width.wrapping_mul(height)).expect("小さい絵")];
    one(Bitmap::Device(Device { width, height, format: Format::Screen, pixels, spare: Spare::Zero }))
}

fn dc(surface: Surface) -> DcState {
    DcState::new(Made {
        surface,
        brush: Hgdi(1),
        palette: Hgdi(2),
        pen: ChosenPen::new(Hgdi(3)),
        attributes: Attributes::new(STANDARD),
        font: ChosenFont::new(Hgdi(4)),
        system: None,
    })
}

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn rect(left: u32, top: u32, right: u32, bottom: u32) -> Area {
    Area { left: left.into(), top: top.into(), right: right.into(), bottom: bottom.into() }
}

/// 帯を書いて読み返す。
fn round(canvas: &mut Fake, memory: &mut BTreeMap<u32, u8>, pixels: &Pixels, area: Area, fill: u8) -> Result<(), TestCaseError> {
    let band = band_of(pixels, area).expect("面の中の帯");
    let mut guest = Guest::new(memory, process());
    let mut bytes = read(canvas, &mut guest, pixels, band).expect("読める帯");
    bytes.iter_mut().enumerate().for_each(|(at, byte)| *byte = fill.wrapping_add(u8::try_from(at % 251).expect("251 より小さい")));
    write(canvas, &mut guest, pixels, band, &bytes).expect("書ける帯");
    prop_assert_eq!(read(canvas, &mut guest, pixels, band), Ok(bytes));
    Ok(())
}

proptest! {
    /// 装置のビットマップの DC は面の全体と clip の重なりに描け、帯に書いた画素は読み返せる。面の外の帯は壊れた状態。
    #[test]
    fn a_device_bitmap_reads_back_what_was_written(width in 1u32..9, height in 1u32..9, limit in 1u32..9, fill: u8) {
        let mut canvas = device(width, height);
        let mut current = dc(Surface::Bitmap(BITMAP));
        current.system = Some(Region::rect(rect(0, 0, limit, limit)));
        let found = target(&canvas, &current).expect("描ける DC");
        let visible = rect(0, 0, width.min(limit), height.min(limit));
        prop_assert_eq!(found.clip.areas(), &[visible][..]);
        prop_assert!(found.dc.system.is_none());
        prop_assert_eq!(surface_bounds(&canvas, &current), Ok(rect(0, 0, width, height)));
        let mut memory = BTreeMap::new();
        round(&mut canvas, &mut memory, &found.pixels, rect(0, 0, width, height), fill)?;
        round(&mut canvas, &mut memory, &found.pixels, rect(width.saturating_sub(1), 0, width, 1), fill)?;
        prop_assert!(band_of(&found.pixels, rect(0, 0, width, height.wrapping_add(1))).is_err());
    }

    /// DIB の帯はゲストのメモリへ書く。無いメモリは壊れた状態。
    #[test]
    fn a_dib_band_goes_to_guest_memory(width in 1u32..9, height in 1u32..9, fill: u8) {
        let size = sake_raster::geom::Size { width: i32::try_from(width).expect("小さい"), height: i32::try_from(height).expect("小さい") };
        let layout = Layout::new(size, Depth::Rgb32).expect("並び");
        let dib = Dib { bits: Va::new(BITS), mapped: 0x1000, layout, palette: Vec::new() };
        let mut canvas = one(Bitmap::Dib(dib));
        let found = target(&canvas, &dc(Surface::Bitmap(BITMAP))).expect("描ける DC");
        let mut memory: BTreeMap<u32, u8> = (BITS..BITS.wrapping_add(width.wrapping_mul(height).wrapping_mul(4))).map(|at| (at, 0)).collect();
        round(&mut canvas, &mut memory, &found.pixels, rect(0, 0, width, height), fill)?;
        let band = band_of(&found.pixels, rect(0, 0, width, height)).expect("帯");
        let mut none = BTreeMap::new();
        let lost = read(&mut canvas, &mut Guest::new(&mut none, process()), &found.pixels, band);
        prop_assert!(matches!(lost, Err(Halt::Broken(_))));
    }

    /// 既定のビットマップは描ける領域が空で、画面の DC には描けない。
    #[test]
    fn the_default_bitmap_shows_nothing(bitmap in 0u32..20) {
        let canvas = one(Bitmap::Default);
        let found = target(&canvas, &dc(Surface::Bitmap(Hgdi(bitmap)))).expect("描ける DC");
        prop_assert!(found.clip.is_empty());
        let nowhere = matches!(found.pixels, Pixels::Nowhere { .. });
        prop_assert!(nowhere);
        prop_assert!(matches!(target(&canvas, &dc(Surface::Screen)), Err(Halt::Refused(case)) if case == Gdi32Case::DrawToScreenDc.into()));
        prop_assert!(surface_bounds(&canvas, &dc(Surface::Screen)).is_err());
    }

    /// 向きを替えた配置と、標準でない色空間の色の管理だけが描けない。
    #[test]
    fn mirrored_or_managed_dcs_are_not_drawn(layout in 0u32..16, icm in 1u32..3, space in 8u32..10) {
        let mut current = dc(Surface::Screen);
        current.attributes = Attributes::new(Hgdi(space));
        current.attributes.replace(crate::dc::Value::Layout, layout);
        current.attributes.set_icm(icm);
        let expected = if layout & !8 != 0 {
            Some(Gdi32Case::MirroredLayout)
        } else if icm == 2 && space != STANDARD.0 {
            Some(Gdi32Case::ManagedColors)
        } else {
            None
        };
        prop_assert_eq!(undrawable(&current, STANDARD), expected);
    }
}

proptest! {
    #[test]
    fn a_borrowing_child_targets_its_parent((x, y) in (0i32..250, 0i32..180)) {
        let mut canvas = Fake::default();
        let surfaces = canvas.surfaces_mut();
        surfaces.open(Hwnd(1), None, Rect { left: 0, top: 0, right: 300, bottom: 200 }, Reach::Shown);
        surfaces.open(Hwnd(2), Some(Hwnd(1)), Rect { left: x, top: y, right: x.wrapping_add(50), bottom: y.wrapping_add(20) }, Reach::Shown);
        surfaces.lend_to(Hwnd(2), Some(Hwnd(1)));
        let mut state = DcState::new(Made { surface: Surface::Window(Hwnd(2)), brush: Hgdi(1), palette: Hgdi(2), pen: ChosenPen::new(Hgdi(3)), attributes: Attributes::new(STANDARD), font: ChosenFont::new(Hgdi(5)), system: None });
        state.narrowing = Narrowing::Follows;
        let own = own_target(&canvas, &state).unwrap();
        let lent = target(&canvas, &state).unwrap();
        prop_assert_eq!(own.by, sake_geom::Point { x: 0, y: 0 });
        prop_assert_eq!(own.dc.surface(), Surface::Window(Hwnd(2)));
        prop_assert_eq!(lent.by, sake_geom::Point { x, y });
        prop_assert_eq!(lent.dc.surface(), Surface::Window(Hwnd(1)));
        prop_assert_eq!(lent.clip.bounds(), Some(Area { left: 0, top: 0, right: 300, bottom: 200 }));
    }
}
