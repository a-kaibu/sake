//! `PAGE_*` の値の解釈 (`protect`) の全ての 32 ビットの値についての性質。Windows 実機との照合は
//! guest/guard.c・guest/vquery.c の縦断試験。

use super::{PAGE_GUARD, PAGE_NOCACHE, PageProtect, Protect, Protection, protect};

/// 扱える値は値・kome の権限との行き来で元に戻り、見張りは PAGE_NOACCESS に付かず、PAGE_GUARD|PAGE_NOCACHE は
/// 無効 (guest/guard.golden の alloc.noaccess_guard・alloc.guard_only・alloc.guard_nocache)。
#[kani::proof]
#[kani::unwind(6)]
fn protect_values_round_trip() {
    let value: u32 = kani::any();
    let guard = value & PAGE_GUARD != 0;
    match protect(value) {
        Protect::Valid(protection) => {
            assert_eq!(protection.value(), value);
            assert_eq!(protection.guard, guard);
            assert!(!guard || protection.page != PageProtect::NoAccess);
            assert_eq!(Protection::from_prot(protection.prot()), Some(protection));
            assert_eq!(protection.prot().is_guarded(), guard);
        }
        // 四つの権限は見張りの有無によらず扱える。
        Protect::Invalid | Protect::Unsupported(_) => assert!(![0x02, 0x04, 0x20, 0x40].contains(&(value & !PAGE_GUARD))),
    }
    if guard && value & PAGE_NOCACHE != 0 {
        assert_eq!(protect(value), Protect::Invalid);
    }
    assert_eq!(protect(PAGE_GUARD), Protect::Invalid);
    assert_eq!(protect(PAGE_GUARD | 0x01), Protect::Invalid);
}
