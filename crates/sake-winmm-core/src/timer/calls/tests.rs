use proptest::prelude::*;

use super::*;

proptest! {
    /// 旗は測った通りに読む。
    #[test]
    fn flags_are_read_as_measured(flags in prop_oneof![0..0x400u32, any::<u32>()]) {
        let bit = |mask: u32| flags & mask != 0;
        let Some(Taken { way, periodic, synchronous }) = flagged(flags) else {
            prop_assert!(flags & !0x1F1 != 0);
            return Ok(());
        };
        prop_assert!(flags & !0x1F1 == 0);
        prop_assert_eq!((periodic, synchronous), (bit(1), bit(0x100)));
        let want = match (bit(0x10), bit(0x20), bit(0xC0)) {
            (false, false, false) => Notify::Call(9),
            (true, false, false) => Notify::Set(Handle(9)),
            (false, true, false) => Notify::Pulse(Handle(9)),
            _ => Notify::Silent,
        };
        prop_assert_eq!(way.of(9), want);
    }
}
