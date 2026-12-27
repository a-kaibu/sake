use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use sake_winapi::args::FromArg;

use super::*;

/// 道筋を置く番地。
const AT: u32 = 0x1000;

/// 道筋 `bytes` を置いたメモリで `call` を呼ぶ。
fn asked(bytes: &[u8], call: impl FnOnce(Guest<'_>) -> Result<Answer, Halt>) -> Result<Answer, Halt> {
    let mut memory: BTreeMap<u32, u8> = (AT..).zip(bytes.iter().copied()).collect();
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    call(Guest::new(&mut memory, process))
}

proptest! {
    #[test]
    fn the_drive_form_is_checked_before_the_level(first in any::<u16>(), second in prop_oneof![Just(0x3A_u16), any::<u16>()], level in 0_u32..6) {
        let drive = char::from_u32(u32::from(first)).is_some_and(|c| c.is_ascii_alphabetic()) && second == u16::from(b':');
        let expected = match (drive, level) {
            (false, _) => WinError::BAD_DEVICE,
            (true, 1 | 2) => WinError::NOT_CONNECTED,
            (true, _) => WinError::INVALID_LEVEL,
        };
        prop_assert_eq!(status(Head { first, second }, level), expected);
    }

    /// 同じ文字の道筋は、A でも W でも同じ答えになる。
    #[test]
    fn narrow_and_wide_paths_answer_alike(path in "[A-Za-z:\\\\ ]{0,6}", level in 0_u32..4, size in prop_oneof![Just(0_u32), Just(0x2000)]) {
        let narrow: Vec<u8> = path.bytes().chain([0]).collect();
        let wide: Vec<u8> = path.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let args = (Va::new(0), Va::new(size));
        let a = asked(&narrow, |guest| universal_name_a(guest, (TextIn::from_arg(AT), InfoClass(level), args.0, args.1)));
        let w = asked(&wide, |guest| universal_name_w(guest, (TextIn::from_arg(AT), InfoClass(level), args.0, args.1)));
        prop_assert_eq!(a, w);
    }
}
