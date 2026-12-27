use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::*;

const AT: u32 = 0x1_0000;

/// プロセスが一つある kome。
fn process() -> (Kernel, ProcessId) {
    let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
    let process = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap().0;
    (kernel, process)
}

/// `bytes` を [`AT`] に置いたメモリで、`flags` の渡し方の項目一つを知らせる。
fn notify(namespace: &mut Namespace, bytes: &[u8], flags: u32, at: u32) -> Result<Option<u32>, Halt> {
    let mut memory: BTreeMap<u32, u8> = (AT..).zip(bytes.iter().copied()).collect();
    let (_kernel, id) = process();
    let state = Notifier { namespace, guest: Guest::new(&mut memory, id) };
    sh_change_notify(state, (Number(2), Flags(flags), Va::new(at), Va::new(0))).map(|answer| answer.error.map(WinError::number))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どんな呼び出しの列でも、最後のエラーは文字列の項目を渡すまで ERROR_MOD_NOT_FOUND で、渡した後は 0 (知らない渡し方の項目は
    /// 変えない)。
    #[test]
    fn the_error_follows_the_names(calls in proptest::collection::vec((prop_oneof![0u32..10, Just(0xFF), Just(0x103), Just(0x1001)], any::<bool>()), 1..8)) {
        let mut namespace = Namespace::default();
        let mut named = false;
        for (flags, given) in calls {
            let kind = flags & 0xFF;
            named |= given && matches!(kind, 1 | 2 | 4..=7);
            let expected = match (named, given && kind >= 8) {
                (false, _) => Some(0x7E),
                (true, true) => None,
                (true, false) => Some(0),
            };
            prop_assert_eq!(notify(&mut namespace, &[0, 0], flags, if given { AT } else { 0 }), Ok(expected));
        }
    }

    /// 終わりまで置いた項目は読め、終わりの一バイトでも欠けると読めない。
    #[test]
    fn items_are_read_to_their_end(flags in prop_oneof![Just(0u32), Just(1), Just(2), Just(4), Just(5), Just(6), Just(7)], lengths in proptest::collection::vec(2u16..6, 0..4)) {
        let narrow = matches!(flags, 1 | 2 | 4);
        let mut bytes = Vec::new();
        for length in &lengths {
            if flags == 0 {
                bytes.extend_from_slice(&length.to_le_bytes());
                bytes.extend(std::iter::repeat_n(1, usize::from(*length).saturating_sub(2)));
            } else if narrow {
                bytes.push(1);
            } else {
                bytes.extend_from_slice(&[0, 1]);
            }
        }
        bytes.extend_from_slice(if narrow { &[0][..] } else { &[0, 0][..] });
        prop_assert!(notify(&mut Namespace::default(), &bytes, flags, AT).is_ok());
        bytes.pop();
        let cut = notify(&mut Namespace::default(), &bytes, flags, AT);
        prop_assert!(matches!(cut, Err(Halt::Fault(_))));
    }
}
