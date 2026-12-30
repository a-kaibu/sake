use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ErrorCode, HostLong, HostShort, InAddr};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, KeepError, Operation, Step};

use super::{Naming, Ntoa, SetLastError, Texts, inet_addr, swap_long, swap_short};
use crate::address::{dotted, parsed};

pub(crate) fn process() -> kome::ProcessId {
    kome::ProcessId::saved(1, core::num::NonZeroU32::MIN, kome::InstanceId::new(1))
}

/// `from` から `len` バイトを読み書きできるメモリ。
pub(crate) fn memory(from: u32, len: u32) -> BTreeMap<u32, u8> {
    (from..from.wrapping_add(len)).map(|at| (at, 0xCC)).collect()
}

fn value(answer: Result<Answer, Halt>) -> u32 {
    answer.map(|answer| answer.value).unwrap()
}

proptest! {
    /// 並びの入れ替えは二度で元に戻り、短い方は下の 16 ビットだけを返す。
    #[test]
    fn swaps_are_involutions(word in any::<u32>()) {
        let long = value(swap_long((), (HostLong(word),)));
        prop_assert_eq!(value(swap_long((), (HostLong(long),))), word);
        let short = value(swap_short((), (HostShort(word),)));
        prop_assert!(short <= 0xFFFF);
        prop_assert_eq!(value(swap_short((), (HostShort(short),))), word & 0xFFFF);
    }

    /// inet_addr は読んだ文字列の解き方どおりに、上下を入れ替えて返す。
    #[test]
    fn addresses_are_parsed(address in any::<u32>()) {
        let text = dotted(address);
        let mut memory = memory(0x100, 32);
        for (at, byte) in (0x100_u32..).zip(&text) {
            memory.insert(at, *byte);
        }
        let answer = value(inet_addr(Guest::new(&mut memory, process()), (Va::new(0x100),)));
        let expected = parsed(&text[..text.len().saturating_sub(1)]).map(u32::swap_bytes).unwrap();
        prop_assert_eq!(answer, expected);
    }

    /// WSASetLastError は番号をそのまま頼む。
    #[test]
    fn the_number_is_kept(number in any::<u32>()) {
        prop_assert_eq!(SetLastError::start((), (ErrorCode(number),)), Ok(Step::Ask(KeepError(number), ())));
    }

    /// inet_ntoa は初めに 16 バイトを取り、二度目は同じ入れ物を使う。終わったスレッドの入れ物は一度だけ返る。
    #[test]
    fn the_buffer_is_kept_per_thread(first in any::<u32>(), second in any::<u32>()) {
        let [thread, _] = sake_testkit::some_threads().unwrap();
        let (mut texts, mut memory) = (Texts::default(), memory(0x200, 16));
        let start = Ntoa::start(Naming { texts: &mut texts, thread, guest: Guest::new(&mut memory, process()) }, (InAddr(first),));
        let Ok(Step::Ask(asked, next)) = start else { panic!("入れ物を頼まない") };
        prop_assert_eq!(asked.0, vec![16]);
        let done = Ntoa::resume(Naming { texts: &mut texts, thread, guest: Guest::new(&mut memory, process()) }, next, Some(vec![0x200]));
        let done = matches!(done, Ok(Step::Done(Answer { value: 0x200, .. })));
        prop_assert!(done);
        let again = Ntoa::start(Naming { texts: &mut texts, thread, guest: Guest::new(&mut memory, process()) }, (InAddr(second),));
        let again = matches!(again, Ok(Step::Done(Answer { value: 0x200, .. })));
        prop_assert!(again);
        prop_assert_eq!([texts.left(thread), texts.left(thread)], [Some(0x200), None]);
    }
}
