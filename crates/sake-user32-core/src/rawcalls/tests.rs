use core::num::NonZeroU32;
use kome::{InstanceId, ProcessId, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Handle, Hwnd, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::{Data, Registered, Registry, get_raw_input_data, get_registered_raw_input_devices, register_raw_input_devices};
use crate::rawreg::Registrations;
use crate::testing::{guest_of, memory_at, thread_of};

/// [`guest_of`] のメモリの持ち主。
const fn caller() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

proptest! {
    /// 受けられない組 (頁 0) があれば、先の組も置かない。
    #[test]
    fn registrations_change_only_when_every_pair_is_taken(second_page in 0u32..3) {
        let mouse = 1 | 2 << 16;
        let mut memory = memory_at(0x100, &[mouse, 0, 0, second_page | 6 << 16, 0, 0]);
        let mut registrations = BTreeMap::new();
        let guest = guest_of(&mut memory);
        let process = caller();
        let view = Registry { registrations: &mut registrations, owners: BTreeMap::new(), process, guest };
        let answer = register_raw_input_devices(view, (Va::new(0x100), DataLength(2), DataLength(12)));
        if second_page == 0 {
            prop_assert!(registrations.is_empty());
            prop_assert!(matches!(answer, Ok(given) if given.value == FALSE));
        } else {
            prop_assert!(answer == Ok(Answer::new(TRUE)));
            prop_assert!(registrations.get(&process).map(|held: &Registrations| held.0.len()) == Some(2));
        }
    }

    /// 頁と使い道の順に書き、数を返す。
    #[test]
    fn the_registrations_are_listed_in_order(usage in 3u16..100) {
        let mut memory = memory_at(0x100, &[2]);
        let mut held = Registrations::default();
        for usage in [usage, 2] {
            held.0.insert((1, usage), crate::rawreg::Registration { flags: 0, target: u32::from(usage) });
        }
        let guest = guest_of(&mut memory);
        let view = Registered { registrations: Some(&held), guest };
        let answer = get_registered_raw_input_devices(view, (Va::new(0x110), Va::new(0x100), DataLength(12)));
        prop_assert!(answer == Ok(Answer::new(2)));
        prop_assert!(memory.get(&0x112).copied() == Some(2));
        prop_assert!(memory.get(&0x110).copied() == Some(1));
    }

    /// 使えないハンドルは、入れ物があれば大きさに 8 を足して失敗する。
    #[test]
    fn a_short_room_is_told_the_wider_size(room in 0u32..1000) {
        let raws = BTreeMap::new();
        let mut memory = memory_at(0x100, &[room]);
        let thread: ThreadId = thread_of(1);
        let view = Data { raws: &raws, thread, guest: guest_of(&mut memory) };
        let answer = get_raw_input_data(view, (Handle(5), Number(0x1000_0003), Va::new(0x200), Va::new(0x100), DataLength(16)));
        prop_assert!(matches!(answer, Ok(given) if given.value == u32::MAX));
        prop_assert!(memory.get(&0x100).copied() == Some(room.wrapping_add(8).to_le_bytes()[0]));
    }
}

/// `Hwnd` の受け手が別のプロセスの組は断る。
#[test]
fn another_processes_window_is_refused() {
    let mut memory = memory_at(0x100, &[1 | 2 << 16, 0, 0x1001_0000]);
    let mut registrations = BTreeMap::new();
    let guest = guest_of(&mut memory);
    let process = caller();
    let owners = BTreeMap::from([(Hwnd(0x1001_0000), false)]);
    let view = Registry { registrations: &mut registrations, owners, process, guest };
    assert!(register_raw_input_devices(view, (Va::new(0x100), DataLength(1), DataLength(12))).is_err());
}
