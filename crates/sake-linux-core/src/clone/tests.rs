use proptest::prelude::*;

use super::{arguments, combined, readable, shape, Kind, Refused, Sharing};
use crate::errno::Errno;

/// 欄の並びの `struct clone_args`。
fn record(words: &[u64]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 扱える旗の組。
fn handled() -> impl Strategy<Value = u64> {
    prop::sample::subsequence(vec![0x100_u64, 0x2000, 0x4000, 0x10_0000, 0x20_0000, 0x80_0000, 0x100_0000], 0..=7).prop_map(|flags| flags.iter().sum())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn flags_choose_the_shape(flags in handled()) {
        let (same, waits) = (flags & 0x100 != 0, flags & 0x4000 != 0);
        match shape(flags, 17) {
            Ok(cloning) => {
                let expected = match (same, waits) {
                    (true, true) => Sharing::Borrow,
                    (false, true) => Sharing::CopyAndWait,
                    (false | true, false) => Sharing::Copy,
                };
                prop_assert_eq!(cloning.kind, Kind::Process { sharing: expected, resets_handlers: false });
                prop_assert_eq!(cloning.tells_parent, flags & 0x10_0000 != 0);
                prop_assert_eq!(cloning.clears, flags & 0x20_0000 != 0);
                prop_assert_eq!(cloning.tells_child, flags & 0x100_0000 != 0);
                prop_assert!(!cloning.sets_tls);
                prop_assert_eq!((cloning.asks_trace, cloning.untraced), (flags & 0x2000 != 0, flags & 0x80_0000 != 0));
            }
            Err(refused) => {
                prop_assert_eq!(refused, Refused::Unsupported);
                prop_assert!(same && !waits);
            }
        }
        let low = u32::try_from(flags).unwrap();
        prop_assert_eq!(combined(low | 0x11), shape(flags, 17));
        prop_assert_eq!(combined(low | 0xA), Err(Refused::Unsupported));
    }

    #[test]
    fn threads_share_everything(dropped in prop::sample::select(vec![0_u64, 0x100, 0x200, 0x400, 0x800, 0x4_0000]), more in prop::sample::subsequence(vec![0x8_0000_u64, 0x10_0000, 0x20_0000, 0x100_0000], 0..=4), signal in 0_u64..64) {
        let extra: u64 = more.iter().sum();
        let flags = (0x5_0F00 | extra) & !dropped;
        let expected = match dropped {
            0 => Ok(Kind::Thread),
            // (シグナルの動作やメモリを分け合わないスレッドは Linux も断る)
            0x100 | 0x800 => Err(Refused::Errno(Errno::Invalid)),
            _ => Err(Refused::Unsupported),
        };
        let found = shape(flags, signal);
        prop_assert_eq!(found.map(|cloning| cloning.kind), expected);
        if let Ok(cloning) = found {
            prop_assert_eq!(cloning.sets_tls, extra & 0x8_0000 != 0);
            prop_assert_eq!(cloning.clears, extra & 0x20_0000 != 0);
        }
    }

    #[test]
    fn sizes_are_bounded(size in 0_u64..10_000) {
        let expected = match size {
            0..64 => Err(Errno::Invalid),
            64..=4096 => Ok(usize::try_from(size).unwrap()),
            _ => Err(Errno::ArgumentsTooLong),
        };
        prop_assert_eq!(readable(size), expected);
    }

    #[test]
    fn the_fields_are_read(flags in handled(), child in any::<u64>(), parent in any::<u64>(), stack in 1_u64..1 << 40, size in 1_u64..1 << 20, cleared in any::<bool>(), extra in 0_usize..3) {
        let flags = flags | if cleared { 0x1_0000_0000 } else { 0 };
        let mut text = record(&[flags, 0, child, parent, 17, stack, size, 0]);
        match arguments(&text, false) {
            Ok(read) => {
                prop_assert_eq!(read.stack, stack.saturating_add(size));
                prop_assert_eq!(read.child_id_at, child);
                prop_assert_eq!(read.parent_id_at, parent);
                let reset = matches!(read.cloning.kind, Kind::Process { resets_handlers, .. } if resets_handlers == cleared);
                prop_assert!(reset);
            }
            Err(refused) => prop_assert_eq!(refused, Refused::Unsupported),
        }
        // (後の版の欄は、0 なら同じ)
        let whole = arguments(&text, false);
        text.resize(extra.saturating_mul(8).saturating_add(88), 0);
        prop_assert_eq!(arguments(&text, false), whole);
        text.push(1);
        if text.len() > 89 {
            prop_assert_eq!(arguments(&text, false), Err(Refused::Errno(Errno::ArgumentsTooLong)));
        }
    }

    #[test]
    fn linux_refuses_these(case in 0_usize..7, privileged in any::<bool>()) {
        let base = [0_u64, 0, 0, 0, 17, 0, 0, 0, 0, 0, 0];
        let mut words = base;
        let (index, value) = [(0, 0x40_0000_u64), (0, 0x1_0000_0800), (0, 1 << 40), (4, 65), (5, 4096), (9, 33), (0, 0x1_0000)][case];
        words[index] = value;
        prop_assert_eq!(arguments(&record(&words), privileged), Err(Refused::Errno(Errno::Invalid)));
        let mut numbered = base;
        (numbered[8], numbered[9]) = (4096, 1);
        let expected = if privileged { Refused::Unsupported } else { Refused::Errno(Errno::NotPermitted) };
        prop_assert_eq!(arguments(&record(&numbered), privileged), Err(expected));
    }
}
