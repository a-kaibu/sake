//! GetIconInfo の面の写し方。

use proptest::prelude::*;
use sake_gdi32_core::packed::Pixels;
use sake_gdi32_core::surface::Rgb;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hicon;
use sake_winapi::error::WinError;
use sake_winapi::portable::{IconInfoOut, Portable};
use sake_winapi::step::{Operation, Step};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::{Colors, GetIconInfo, Planes, Reading, View, Writing, copied, listed, planes_of, resource};
use crate::captionicons::CaptionIcons;
use crate::cases::User32Case;
use crate::cursors::calls::{SharedCursors, SharedHandles};
use crate::cursors::{ARROW, Cursor, Cursors, Hcursor, IconSize, Mono, Picture, Xor};
use crate::testing::guest_of;

const W: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
const B: Rgb = Rgb { red: 0, green: 0, blue: 0 };

fn cursor(and: Vec<u8>, xor: Xor) -> Cursor {
    Cursor { hot: sake_geom::Point { x: 1, y: 2 }, size: sake_geom::Size { width: 3, height: 1 }, and, xor, odd: false }
}

#[test]
fn a_mono_cursor_stacks_its_planes() {
    let mono = planes_of(&cursor(vec![0b1100_0000, 0], Xor::Mono(vec![0b0110_0000, 0])));
    assert_eq!(mono, Planes { icon: false, hot: sake_geom::Point { x: 1, y: 2 }, size: sake_geom::Size { width: 3, height: 1 }, tall: 2, mask: vec![W, W, B, B, W, W], colors: Colors::None });
    let colored = planes_of(&cursor(vec![0b1100_0000, 0], Xor::Color(vec![0x0001_0203, 0x00FF_FFFF, 0])));
    assert_eq!(colored.mask, [W, W, B]);
    assert_eq!(colored.colors, Colors::Drawn(Pixels { colors: vec![Rgb { red: 1, green: 2, blue: 3 }, W, B], spare: None }));
    let solid = planes_of(&cursor(vec![0b0100_0000, 0], Xor::Solid(vec![0xFF01_0203, 0, 0x80FF_FFFF])));
    assert_eq!(solid.colors, Colors::Drawn(Pixels { colors: vec![Rgb { red: 1, green: 2, blue: 3 }, B, W], spare: Some(vec![0xFF, 0, 0x80]) }));
}

#[test]
fn an_odd_mask_keeps_its_last_row() {
    let odd = planes_of(&Cursor { odd: true, ..cursor(vec![0b1100_0000, 0], Xor::Mono(vec![0b0110_0000, 0, 0b0010_0000, 0])) });
    assert_eq!((odd.size, odd.tall, odd.mask), (sake_geom::Size { width: 3, height: 1 }, 3, vec![W, W, B, B, W, W, B, B, W]));
}

const SHARED: SharedHandles = SharedHandles { icons: SharedCursors { first: 0x0001_0005, count: 2 }, cursors: SharedCursors { first: 0x0001_0009, count: 2 } };
/// IDC_ARROW の共有のハンドル。
const STOCK_ARROW: Hcursor = Hcursor(0x0001_0009);
/// ICONINFO を書く番地。
const INFO: u32 = 0x1000;

fn reading<'a>(cursors: &'a Cursors, made: &'a CaptionIcons) -> Reading<'a> {
    Reading { cursors, made, shared: SHARED, arrow: STOCK_ARROW }
}

#[test]
fn a_created_icon_is_listed_but_not_shown_by_get_icon_info() {
    let mut cursors = Cursors::default();
    let made = CaptionIcons::default();
    let icon = cursors.create_icon(Picture::Mono(Mono { size: sake_geom::Size { width: 8, height: 1 }, planes: [vec![0x0F, 0], vec![0xF0, 0]] })).unwrap();
    assert_eq!(copied(&reading(&cursors, &made), icon), Err(User32Case::SystemCursorPlanes));
    assert_eq!(listed(&reading(&cursors, &made), icon).unwrap().map(|planes| (planes.size, planes.tall, planes.colors)), Some((sake_geom::Size { width: 8, height: 1 }, 2, Colors::None)));
}

#[test]
fn undrawn_pictures_are_refused() {
    let mut cursors = Cursors::default();
    let made = CaptionIcons::default();
    let icon = cursors.insert_icon(0x0040_0000, sake_pe::Key::Id(1), IconSize::Default).unwrap();
    let extracted = cursors.create_icon(Picture::Folder).unwrap();
    for handle in [ARROW, Hcursor(SHARED.cursors.first + 2), icon, extracted] {
        assert_eq!(copied(&reading(&cursors, &made), handle), Err(User32Case::SystemCursorPlanes), "{handle:?}");
    }
    assert!(copied(&reading(&cursors, &made), STOCK_ARROW).unwrap().is_some());
    let drawn = cursors.insert(cursor(vec![0, 0], Xor::Mono(vec![0, 0]))).unwrap();
    assert!(copied(&reading(&cursors, &made), drawn).unwrap().is_some());
    cursors.doomed.insert(drawn);
    assert_eq!(copied(&reading(&cursors, &made), drawn), Err(User32Case::UncreatedOrDyingCursor));
    assert_eq!(copied(&reading(&cursors, &made), Hcursor(0)), Ok(None));
}

proptest! {
    #[test]
    fn a_listed_created_icon_stacks_both_planes(and: [u8; 2], xor: [u8; 2]) {
        let mut cursors = Cursors::default();
        let made = CaptionIcons::default();
        let icon = cursors.create_icon(Picture::Mono(Mono { size: sake_geom::Size { width: 16, height: 1 }, planes: [and.to_vec(), xor.to_vec()] })).unwrap();
        let planes = listed(&reading(&cursors, &made), icon).unwrap().unwrap();
        let bit = |bytes: [u8; 2]| (0u32..16).map(|at| if u16::from_be_bytes(bytes).wrapping_shl(at) & 0x8000 == 0 { B } else { W }).collect::<Vec<_>>();
        prop_assert_eq!(planes.mask, [bit(and), bit(xor)].concat());
    }

    /// 無いハンドルは何も書かずに ERROR_INVALID_CURSOR_HANDLE。在るハンドルは作ったビットマップのハンドルと熱点を書いて TRUE。
    #[test]
    fn the_info_names_the_made_bitmaps(mask in any::<u32>(), color in any::<u32>(), x in 0_i32..64, y in 0_i32..64) {
        let mut cursors = Cursors::default();
        let made = CaptionIcons::default();
        let drawn = cursors.insert(Cursor { hot: sake_geom::Point { x, y }, ..cursor(vec![0, 0], Xor::Mono(vec![0, 0])) }).ok_or_else(|| TestCaseError::fail("作れない"))?;
        let info = IconInfoOut::from_slot(u64::from(INFO), Word::Narrow).map_err(|_| TestCaseError::fail("番地"))?;
        let mut memory: BTreeMap<u32, u8> = (INFO..INFO + 20).map(|at| (at, 0xAA)).collect();
        let missing = GetIconInfo::start(View { reading: reading(&cursors, &made), guest: guest_of(&mut memory) }, (Hicon(0), info));
        let Ok(Step::Done(answer)) = missing else { return Err(TestCaseError::fail("写した")) };
        prop_assert_eq!((answer.value, answer.error), (FALSE, Some(WinError::INVALID_CURSOR_HANDLE)));
        let started = GetIconInfo::start(View { reading: reading(&cursors, &made), guest: guest_of(&mut memory) }, (Hicon(drawn.0), info));
        let Ok(Step::Ask(_, next)) = started else { return Err(TestCaseError::fail("尋ねない")) };
        let next: Writing = next;
        let resumed = GetIconInfo::resume(View { reading: reading(&cursors, &made), guest: guest_of(&mut memory) }, next, [mask, color]);
        prop_assert!(matches!(resumed, Ok(Step::Done(answer)) if answer.value == TRUE));
        let written: Vec<u8> = (INFO..INFO + 20).filter_map(|at| memory.get(&at).copied()).collect();
        let expected: Vec<u8> = [0, x.cast_unsigned(), y.cast_unsigned(), mask, color].iter().flat_map(|word| word.to_le_bytes()).collect();
        prop_assert_eq!(written, expected);
    }
}

/// 幅と高さ 16 の 1 ビットの像 (見出し、色の表 2 色、XOR の面、AND の面)。
fn icon_image(plane: u8) -> Vec<u8> {
    let mut image = Vec::new();
    for word in [40_u32, 16, 32] {
        image.extend(word.to_le_bytes());
    }
    image.extend(1_u16.to_le_bytes());
    image.extend(1_u16.to_le_bytes());
    image.resize(40, 0);
    image.extend([0, 0, 0, 0, 255, 255, 255, 0]);
    image.resize(image.len().saturating_add(128), plane);
    image
}

#[test]
fn a_short_image_is_refused() {
    assert_eq!(resource(&[40, 0, 0, 0], 16), Err(User32Case::CursorImageForm));
}

proptest! {
    #[test]
    fn a_resource_icon_is_listed_at_the_asked_side(plane in any::<u8>(), side in prop_oneof![Just(16_u32), Just(32)]) {
        let planes = resource(&icon_image(plane), side).map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        prop_assert_eq!(planes.size, sake_geom::Size { width: side, height: side });
        prop_assert!(planes.icon);
    }
}
