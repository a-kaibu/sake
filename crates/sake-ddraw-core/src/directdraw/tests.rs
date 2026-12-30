use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags, Handle};
use sake_winapi::guest::Va;

use super::calls;
use super::mode::{DEFAULT_MODE, NOW_RATE, Shown, mode_desc};
use crate::borrow::bench::{OUT, THIS, memory, run, table, word};
use crate::codes::{DD_OK, DDERR_ALREADYINITIALIZED, DDERR_NOEXCLUSIVEMODE};
use crate::faces::{DescForm, DrawVersion, Maker};
use crate::held::Device;
use crate::objects::{Kind, Table};

fn directdraw(change: impl FnOnce(&mut Device)) -> Table {
    let mut device = Device::new(DrawVersion::Seventh, Maker::Ex);
    change(&mut device);
    table(Kind::Device(Box::new(device)))
}

#[test]
fn ddraw_queries_need_an_initialized_directdraw() {
    let mut table = directdraw(|device| device.pending = true);
    let mut memory = memory();
    assert!(table.directdraw(THIS.0).is_err());
    assert!(table.uninitialized(THIS.0));
    assert!(run(&mut table, &mut memory, |state| calls::initialize_dd(state, (THIS, Va::new(0)))).is_ok_and(|answer| answer == sake_winapi::step::Answer::new(DD_OK)));
    assert!(!table.uninitialized(THIS.0));
    assert!(run(&mut table, &mut memory, |state| calls::initialize_dd(state, (THIS, Va::new(0)))).is_ok_and(|answer| answer == sake_winapi::step::Answer::new(DDERR_ALREADYINITIALIZED)));
    assert_eq!(table.draw_version(THIS.0).ok(), Some(DrawVersion::Seventh));
}

proptest! {
    #[test]
    fn ddraw_fixed_queries_write_their_words(exclusive: bool, caps: u32, flags: u32) {
        let mut table = directdraw(|device| device.exclusive = exclusive);
        let mut memory = memory();
        let answer = sake_winapi::step::Answer::new;
        prop_assert_eq!(run(&mut table, &mut memory, |state| calls::compact(state, (THIS,))).ok(), Some(answer(if exclusive { DD_OK } else { DDERR_NOEXCLUSIVEMODE })));
        prop_assert_eq!(run(&mut table, &mut memory, |state| calls::get_monitor_frequency(state, (THIS, OUT))).ok(), Some(answer(DD_OK)));
        prop_assert_eq!(word(&mut memory, OUT), 100);
        prop_assert!(run(&mut table, &mut memory, |state| calls::get_scan_line(state, (THIS, OUT))).is_ok());
        prop_assert!(run(&mut table, &mut memory, |state| calls::get_vertical_blank_status(state, (THIS, OUT))).is_ok());
        prop_assert_eq!(word(&mut memory, OUT), 0);
        prop_assert!(run(&mut table, &mut memory, |state| calls::wait_for_vertical_blank(state, (THIS, Flags(flags), Handle(0)))).is_ok());
        prop_assert!(run(&mut table, &mut memory, |state| calls::flip_to_gdi_surface(state, (THIS,))).is_ok());
        prop_assert!(run(&mut table, &mut memory, |state| calls::get_four_cc_codes(state, (THIS, OUT, OUT))).is_ok());
        prop_assert!(run(&mut table, &mut memory, |state| calls::test_cooperative_level(state, (THIS,))).is_err());
        let vid = Va::new(0x404);
        crate::borrow::bench::poke(&mut memory, OUT, &caps.to_le_bytes());
        prop_assert!(run(&mut table, &mut memory, |state| calls::get_available_vid_mem(state, (THIS, OUT, vid, Va::new(0x408)))).is_ok());
        prop_assert_eq!(word(&mut memory, vid).wrapping_sub(word(&mut memory, Va::new(0x408))), 0x00e1_0000);
        prop_assert!(run(&mut table, &mut memory, |state| calls::add_ref(state, (ComObject(THIS.0),))).is_ok());
    }

    #[test]
    fn ddraw_display_mode_descriptions_follow_the_form(width in 1u32..4096, height in 1u32..4096) {
        let shown = Shown { mode: (width, height, 32), rate: NOW_RATE };
        let long = mode_desc(shown, DescForm::Second).unwrap();
        let short = mode_desc(shown, DescForm::First).unwrap();
        prop_assert_eq!((long.len(), short.len()), (0x7c, 0x6c));
        prop_assert_eq!(&long[4..0x6c], &short[4..]);
        let mut table = directdraw(|device| device.display.mode = Some((width, height, 32)));
        let mut memory = crate::borrow::bench::memory();
        prop_assert!(run(&mut table, &mut memory, |state| calls::get_display_mode(state, (THIS, OUT))).is_ok());
        prop_assert_eq!((word(&mut memory, Va::new(0x408)), word(&mut memory, Va::new(0x40c))), (height, width));
        prop_assert!(run(&mut table, &mut memory, |state| calls::get_device_identifier(state, (THIS, Va::new(0), Flags(0)))).is_ok());
        prop_assert_eq!(DEFAULT_MODE, (2560, 1440, 32));
    }
}
