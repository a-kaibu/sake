//! 装置の値を尋ねる方法と決める方法の性質の試験。

use std::rc::Rc;

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags, Number, WorkOrder};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::*;
use crate::object::testing::{OUT, ROOM, THIS, a_device, memory, table, words};

/// 装置と文脈の表で `call` を呼び、戻り値と出力先の語を返す。
fn ask<A>(objects: &Objects<Kind>, call: fn(Described<'_>, A) -> Result<Answer, Halt>, args: A) -> Result<(u32, Vec<u32>), Halt> {
    let mut memory = memory(0);
    let answer = call(Described { objects, guest: Guest::sole(&mut memory) }, args)?;
    Ok((answer.value, words(&memory)))
}

/// 直ちの文脈を持つ装置の表。
fn device_table() -> Objects<Kind> {
    crate::object::testing::contexts(None).0
}

proptest! {
    #[test]
    fn a_device_tells_how_it_was_made(_seed in any::<u8>()) {
        let objects = device_table();
        let this = (ComObject(THIS),);
        prop_assert_eq!(ask(&objects, get_feature_level, this), Ok((0xB000, vec![])));
        prop_assert_eq!(ask(&objects, get_creation_flags, this), Ok((0, vec![])));
        prop_assert_eq!(ask(&objects, succeed_on_device, this), Ok((0, vec![])));
        prop_assert_eq!(ask(&objects, check_counter_info, (ComObject(THIS), Va::new(OUT))), Ok((0, vec![0, 0, 1])));
    }

    #[test]
    fn a_setting_is_kept_when_in_range(raise in 0u32..4, urgency in -20i32..20, latency in 0u32..40) {
        let mut objects = table(a_device());
        let set = set_exception_mode(&mut objects, (ComObject(THIS), Flags(raise))).expect("装置");
        prop_assert_eq!(set.value == 0, raise <= 1);
        let kept = if raise <= 1 { raise } else { 0 };
        prop_assert_eq!(ask(&objects, get_exception_mode, (ComObject(THIS),)), Ok((kept, vec![])));
        let set = set_thread_priority(&mut objects, (ComObject(THIS), WorkOrder(urgency))).expect("装置");
        let taken = (-7..=7).contains(&urgency);
        prop_assert_eq!(set.value == 0, taken);
        let kept = if taken { urgency } else { 0 };
        prop_assert_eq!(ask(&objects, get_thread_priority, (ComObject(THIS), Va::new(OUT))), Ok((0, vec![kept.cast_unsigned()])));
        let set = set_frame_latency(&mut objects, (ComObject(THIS), Number(latency))).expect("装置");
        prop_assert_eq!(set.value == 0, latency <= 16);
        let kept = if latency <= 16 { latency } else { 3 };
        prop_assert_eq!(ask(&objects, get_frame_latency, (ComObject(THIS), Va::new(OUT))), Ok((0, vec![kept])));
        prop_assert_eq!(ask(&objects, get_frame_latency, (ComObject(THIS), Va::new(0))), Ok((0x887A_0001, vec![])));
    }

    #[test]
    fn only_a_command_list_has_context_flags(_seed in any::<u8>()) {
        let list = table(Kind::Child(Child::List(Rc::new(Vec::new()))));
        prop_assert_eq!(ask(&list, get_list_flags, (ComObject(THIS),)), Ok((0, vec![])));
        prop_assert!(ask(&table(a_device()), get_list_flags, (ComObject(THIS),)).is_err());
    }

    #[test]
    fn the_text_filter_size_is_nothing(width in any::<u32>(), height in any::<u32>()) {
        let objects = table(a_device());
        let args = (ComObject(THIS), Va::new(OUT), Va::new(0));
        prop_assert_eq!(ask(&objects, get_text_filter_size10, args), Ok((0, vec![0])));
        prop_assert_eq!(ask(&objects, set_text_filter_size10, (ComObject(THIS), Number(width), Number(height))), Ok((0, vec![])));
    }

    #[test]
    fn the_protection_flag_returns_the_last_one(on in any::<u32>()) {
        let mut objects = table(a_device());
        let before = set_protected(&mut objects, (ComObject(THIS), Number(on))).expect("装置").value;
        prop_assert_eq!(before, 0);
        let now = get_protected(&mut objects, (ComObject(THIS),)).expect("装置").value;
        prop_assert_eq!(now, u32::from(on != 0));
        prop_assert!(get_protected(&mut objects, (ComObject(ROOM),)).is_err());
    }
}
