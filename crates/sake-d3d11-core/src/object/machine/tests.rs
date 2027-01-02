//! アダプタと出力の方法の性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DxgiFormat, Flags, Index};
use sake_winapi::step::{Operation, Step};

use super::super::testing::{OUT, ROOM, THIS, a_device, memory, table, words};
use super::*;
use crate::faces::Face;
use crate::watches::Watches;
use crate::object::making::{Making, Which};
use super::handing::{LuidHigh, LuidLow};
use super::memory::{Node, Segment, get_desc3};

/// 画面の大きさ。
const SIZES: [(u32, u32); 2] = [(640, 480), (800, 600)];

fn machine<'a>(objects: &'a Objects<Kind>, memory: &'a mut BTreeMap<u32, u8>) -> Machine<'a> {
    Machine { objects, guest: Guest::sole(memory), screen: [0, 0, 800, 600], sizes: &SIZES, refresh: 64, primary: 7, shared: 9 }
}

fn an_adapter(index: usize) -> Objects<Kind> {
    table(Kind::Adapter { index, watches: Watches::default() })
}

proptest! {
    #[test]
    fn only_the_first_adapter_has_an_output(index in 0usize..2) {
        let objects = an_adapter(index);
        let id = objects.id(THIS).expect("面");
        prop_assert_eq!(shows(&objects, id), Ok(index == 0));
    }

    #[test]
    fn descriptions_grow_by_the_version(index in 0usize..2) {
        let objects = an_adapter(index);
        let methods: [fn(Machine<'_>, (ComObject, Va)) -> Result<Answer, Halt>; 4] = [get_desc, get_desc1, get_desc2, get_desc3];
        let lengths: Vec<usize> = methods
            .into_iter()
            .map(|method| {
                let mut bytes = (0..0x140).map(|at| (OUT.saturating_add(at), 0xAA)).collect::<BTreeMap<u32, u8>>();
                prop_assert!(method(machine(&objects, &mut bytes), (ComObject(THIS), Va::new(OUT))).is_ok());
                Ok(bytes.values().rev().skip_while(|byte| **byte == 0xAA).count())
            })
            .collect::<Result<_, TestCaseError>>()?;
        prop_assert_eq!(lengths, vec![0x124, 0x128, 0x130, 0x130]);
    }

    #[test]
    fn only_direct3d10_has_a_driver_version(first in 0u8..255) {
        let objects = an_adapter(0);
        let mut bytes = memory(0);
        bytes.extend((ROOM..).zip([first; 16]));
        let answer = check_interface_support(machine(&objects, &mut bytes), (ComObject(THIS), Va::new(ROOM), Va::new(OUT)));
        prop_assert_eq!(answer, Ok(Answer::new(UNSUPPORTED)));
        bytes.extend((ROOM..).zip(VERSIONED.concat().into_iter().take(16)));
        let answer = check_interface_support(machine(&objects, &mut bytes), (ComObject(THIS), Va::new(ROOM), Va::new(OUT)));
        prop_assert_eq!(answer, Ok(Answer::fail(WinError::SUCCESS, 0)));
    }

    #[test]
    fn an_output_shows_the_screen(_seed in any::<u8>()) {
        let objects = table(Kind::Output);
        let mut bytes = memory(0);
        prop_assert!(output_desc(machine(&objects, &mut bytes), (ComObject(THIS), Va::new(OUT))).is_ok());
        let written = words(&bytes);
        prop_assert_eq!(written.get(16..).map(<[u32]>::to_vec), Some(vec![0, 0, 800, 600, 1, 1, 7]));
    }

    #[test]
    fn a_short_mode_list_says_more_data(room in 0u32..4) {
        let objects = table(Kind::Output);
        let mut bytes = memory(room);
        let args = (ComObject(THIS), DxgiFormat(28), Flags(0), Va::new(ROOM), Va::new(OUT));
        let answer = get_display_mode_list(machine(&objects, &mut bytes), args);
        prop_assert_eq!(answer, Ok(Answer::new(if room < 2 { MORE_DATA } else { 0 })));
    }

    #[test]
    fn adapters_are_handed_out_in_order(index in 0u32..4) {
        let objects = table(Kind::Factory { first: true, watches: Watches::default() });
        let mut bytes = memory(0);
        let step = EnumAdapters::start(machine(&objects, &mut bytes), (ComObject(THIS), Index(index), Va::new(OUT)));
        let asked = matches!(step, Ok(Step::Ask(Making { which: Which::New { .. }, .. }, _)));
        prop_assert_eq!(asked, index < 2);
        let objects = an_adapter(0);
        let step = EnumOutputs::start(machine(&objects, &mut bytes), (ComObject(THIS), Index(index), Va::new(OUT)));
        let asked = matches!(step, Ok(Step::Ask(..)));
        prop_assert_eq!(asked, index == 0);
        let objects = table(a_device());
        let refused = GetAdapter::start(machine(&objects, &mut bytes), (ComObject(THIS), Va::new(OUT)));
        prop_assert!(refused.is_err());
        prop_assert!(objects.id(THIS).is_some_and(|id| lookup::object_of(&objects, id).is_ok()));
        prop_assert_ne!(Face::Main, Face::Device10);
    }
}

proptest! {
    #[test]
    fn an_adapter_is_found_by_its_luid(low in prop_oneof![Just(0xA100u32), Just(0xA200u32), any::<u32>()], high in 0u32..2) {
        let objects = table(Kind::Factory { first: true, watches: Watches::default() });
        let mut bytes = memory(0);
        bytes.extend((ROOM..).zip(sake_num::guid(0x29038F61_3839_4626_91FD_086879011A05)));
        let args = (ComObject(THIS), LuidLow(low), LuidHigh(high), Va::new(ROOM), Va::new(OUT));
        let step = EnumAdapterByLuid::start(machine(&objects, &mut bytes), args);
        let known = high == 0 && (low == 0xA100 || low == 0xA200);
        prop_assert_eq!(matches!(step, Ok(Step::Ask(Making { which: Which::New { .. }, .. }, _))), known);
        prop_assert!(known || matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(0x887A_0002)));
    }

    #[test]
    fn only_the_local_memory_has_a_budget(node in 0u32..2, segment in 0u32..3) {
        let objects = an_adapter(0);
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Node(node), Segment(segment), Va::new(OUT));
        let answer = query_video_memory(machine(&objects, &mut bytes), args);
        let listed = node == 0 && segment < 2;
        prop_assert_eq!(answer, Ok(Answer::new(if listed { 0 } else { 0x8007_0057 })));
        let budget = if segment == 0 { 9 } else { 0 };
        prop_assert_eq!(words(&bytes), if listed { vec![budget, 0, 0, 0, budget / 2, 0, 0, 0] } else { Vec::new() });
    }
}
