use proptest::prelude::*;

use super::{Declined, Detach, Wanted, detach, root_mode, temporary, wanted};
use crate::volume::Settings;
use crate::errno::Errno;

proptest! {
    /// 伝わり方の旗があれば、他の設定の旗は EINVAL で、`MS_REC` と `MS_SILENT` は変えない。
    #[test]
    fn flags_follow_the_order_of_linux(propagation in 0..4_u32, extra in any::<bool>(), quiet in any::<bool>()) {
        let flag = (1_u32 << 17) << propagation;
        let flags = flag | if quiet { 16384 | 32768 } else { 0 } | if extra { 2 } else { 0 };
        let expected = if extra {
            Err(Declined::Errno(Errno::Invalid))
        } else if propagation == 1 || propagation == 2 {
            Ok(Wanted::Isolate)
        } else {
            Err(Declined::Unsupported)
        };
        prop_assert_eq!(wanted(flags), expected);
        prop_assert_eq!(wanted(0xC0ED_0000 | 4), Ok(Wanted::New { nosuid: false, nodev: true, noexec: false }));
    }

    /// `MS_BIND` は `MS_REC` の他の旗を見ず、`MS_REMOUNT` とは別の使い方。
    #[test]
    fn binding_ignores_the_other_flags(rest: u32) {
        let flags = rest & 0x001F_DFDF | 4096;
        // (付け直しは、下の性質が見る)
        prop_assume!(flags & 32 == 0);
        let expected = { Ok(Wanted::Bind { recursive: flags & 16384 != 0 }) };
        prop_assert_eq!(wanted(flags), expected);
    }

    /// 幾つも書いた `mode` は最後が勝ち、8 進として読む。
    #[test]
    fn the_last_mode_wins(modes in proptest::collection::vec(0..0o10000_u16, 1..4)) {
        let text: Vec<String> = modes.iter().map(|mode| format!("mode={mode:o}")).collect();
        prop_assert_eq!(root_mode(text.join(",").as_bytes()), Ok(*modes.last().unwrap_or(&0)));
        prop_assert_eq!(root_mode(b""), Ok(0o1777));
        prop_assert_eq!(root_mode(b"mode=8"), Err(Declined::Errno(Errno::Invalid)));
        prop_assert_eq!(root_mode(b"nonsense"), Err(Declined::Errno(Errno::Invalid)));
        prop_assert_eq!(root_mode(b"size=1m"), Err(Declined::Unsupported));
    }

    /// `MNT_FORCE` は EPERM、`MNT_EXPIRE` は他と合わせると EINVAL。
    #[test]
    fn forced_and_expiring_unmounts_are_declined(flags in 0..8_u32) {
        let expected = match (flags & 4 != 0, flags & 3 != 0, flags & 1 != 0) {
            (true, true, _) => Err(Declined::Errno(Errno::Invalid)),
            (true, false, _) => Err(Declined::Unsupported),
            (false, _, true) => Err(Declined::Errno(Errno::NotPermitted)),
            (false, _, false) => Ok(if flags & 2 != 0 { Detach::Lazy } else { Detach::Idle }),
        };
        prop_assert_eq!(detach(flags), expected);
        prop_assert_eq!(temporary(Some(b"tmpfs")), Ok(()));
        prop_assert_eq!(temporary(Some(b"nosuchfs")), Err(Declined::Errno(Errno::NoDevice)));
    }
}

proptest! {
    /// `MS_REMOUNT|MS_BIND` は、読み取り専用と nosuid・nodev・noexec の旗をそのまま設定にする。
    #[test]
    fn a_bind_remount_takes_the_settings(bits in proptest::array::uniform4(any::<bool>()), quiet in any::<bool>()) {
        let [read_only, nosuid, nodev, noexec] = bits;
        let flags = [(read_only, 1), (nosuid, 2), (nodev, 4), (noexec, 8), (quiet, 32768)].iter().filter(|(set, _)| *set).fold(32 | 4096, |flags, (_, bit)| flags | bit);
        prop_assert_eq!(wanted(flags), Ok(Wanted::Remount(Settings { read_only, nosuid, nodev, noexec })));
        prop_assert_eq!(wanted(flags & !4096), Err(Declined::Unsupported));
    }
}
