use proptest::prelude::*;
use sake_winapi::portable::WordOut;
use sake_winapi::args::{ComObject, Flags, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{IID_IGRAPHBUILDER, IID_UNKNOWN, Lists, Taskbar, query_interface, set_progress_state, wanted};

proptest! {
    /// 尋ねた口は、答える IID なら自分を渡して参照を一つ増やし、答えない IID は NULL で数を変えない。状態は 0 から 4 だけを扱う。
    #[test]
    fn an_answered_face_is_counted(asked in prop_oneof![Just(IID_UNKNOWN), Just(IID_IGRAPHBUILDER), any::<[u8; 16]>()], flags in 0_u32..8) {
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (0..0x40).map(|at| (at, 0)).collect();
        Guest::sole(&mut memory).write(Va::new(0x10), &asked).unwrap();
        let mut lists = Lists::default();
        lists.insert(8);
        let state = Taskbar { guest: Guest::sole(&mut memory), lists: &mut lists };
        match query_interface(state, (ComObject(8), Va::new(0x10), WordOut::narrow(Va::new(0x30)))) {
            Ok(answer) => {
                let answered = wanted(asked).unwrap();
                let given = u32::from_le_bytes(Guest::sole(&mut memory).read(Va::new(0x30)).unwrap());
                prop_assert_eq!((answer.value == 0, given), (answered, if answered { 8 } else { 0 }));
                prop_assert_eq!(lists.retain(8), Ok(if answered { 3 } else { 2 }));
            }
            Err(halt) => prop_assert!(matches!(halt, Halt::Refused(_))),
        }
        let state = Taskbar { guest: Guest::sole(&mut memory), lists: &mut lists };
        let set = set_progress_state(state, (ComObject(8), Hwnd(0), Flags(flags)));
        prop_assert_eq!(set.is_ok(), flags < 5);
    }

    /// 任意の順の作成・AddRef・Release で、一覧は参照の数だけ Release するまで生き、他の番地は一覧でない。
    #[test]
    fn a_list_lives_until_its_last_release(turns in prop::collection::vec((0_u8..3, 0_u32..3), 0..40)) {
        let mut lists = Lists::default();
        let mut model = [0_u32; 3];
        for (kind, at) in turns {
            let count = model.get_mut(usize::try_from(at).unwrap()).unwrap();
            match kind {
                0 => {
                    if *count == 0 {
                        lists.insert(at);
                        *count = 1;
                    }
                }
                1 => {
                    let got = lists.retain(at).ok();
                    *count = if *count == 0 { 0 } else { count.checked_add(1).unwrap() };
                    prop_assert_eq!(got, Some(*count).filter(|count| *count != 0));
                }
                _ => {
                    let got = lists.drop_one(at).ok().map(|left| left.map_or(0, core::num::NonZeroU32::get));
                    let expected = count.checked_sub(1);
                    *count = expected.unwrap_or(0);
                    prop_assert_eq!(got, expected);
                }
            }
        }
    }
}
