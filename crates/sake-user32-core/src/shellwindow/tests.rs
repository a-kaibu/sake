//! シェルのウィンドウとポインターの機器の答えの性質。比べる相手は Windows 実機の記録 (guest/shellwin.golden) の規則。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_winapi::args::Index;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Memory, Ptr, Va};
use sake_winapi::step::{Answer, Halt};

use super::{NO_POINTER_DEVICES, get_pointer_devices, get_pointer_info, get_shell_window};
use crate::window::SHELL;

/// 書いた所を覚えるメモリ。`closed` なら書けない。
#[derive(Default)]
struct Words {
    written: Vec<(Va, Vec<u8>)>,
    closed: bool,
}

impl Memory for Words {
    fn load(&mut self, _: ProcessId, _: Va, _: &mut [u8]) -> Result<(), Halt> {
        // この二つの関数はゲストのメモリを読まない。
        Err(Halt::Exhausted(kome::Resource::HostMemory))
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        if self.closed {
            return Err(Halt::Exhausted(kome::Resource::HostMemory));
        }
        self.written.push((at, bytes.to_vec()));
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}

/// メモリ `words` を借りたゲストの口。
fn guest(words: &mut Words) -> Guest<'_> {
    Guest::new(words, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)))
}

#[test]
fn the_shell_window_is_fixed() {
    assert_eq!(get_shell_window((), ()), Ok(Answer::new(SHELL)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 機器の数の問い合わせは 0 を書いて TRUE、入れ物があれば何も書かずに 15299、数の番地が NULL なら ERROR_INVALID_PARAMETER。
    /// ポインターの情報はどの番号でも ERROR_INVALID_PARAMETER。
    #[test]
    fn pointer_devices_are_none(count in prop_oneof![Just(0u32), any::<u32>()], devices in prop_oneof![Just(0u32), any::<u32>()], id in any::<u32>()) {
        let mut words = Words::default();
        let got = get_pointer_devices(guest(&mut words), (Va::new(count), Ptr::new(u64::from(devices))));
        let (expected, written) = if count == 0 {
            (Answer::fail(WinError::INVALID_PARAMETER, 0), vec![])
        } else if devices != 0 {
            (Answer::fail(NO_POINTER_DEVICES, 0), vec![])
        } else {
            (Answer::new(1), vec![(Va::new(count), vec![0; 4])])
        };
        prop_assert_eq!(got, Ok(expected));
        prop_assert_eq!(words.written, written);
        prop_assert_eq!(get_pointer_info((), (Index(id), Ptr::new(u64::from(count)))), Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }
}
