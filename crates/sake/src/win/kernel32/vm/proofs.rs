//! `PAGE_*` の値の解釈 (`protect`) と決まった範囲の、全ての 32 ビットの値についての性質。Windows 実機との照合は
//! guest/guard.c・guest/vquery.c の縦断試験。

use super::fixed::{Fixed, next_fixed};
use super::{MEM_COMMIT, PAGE_GUARD, PAGE_NOCACHE, PageProtect, Protect, Protection, USER_LIMIT, protect};
use crate::guest::PAGE;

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
            let page = if protection.page == PageProtect::Execute { PageProtect::ExecuteRead } else { protection.page };
            assert_eq!(Protection::from_prot(protection.prot()), Some(Protection { page, guard }));
            assert_eq!(protection.prot().is_guarded(), guard);
        }
        Protect::WriteCopy(written) => {
            let page = if value & 0x08 != 0 { PageProtect::ReadWrite } else { PageProtect::ExecuteReadWrite };
            assert!([0x08, 0x80].contains(&(value & !PAGE_GUARD)));
            assert_eq!(written, Protection { page, guard });
        }
        // 五つの権限は見張りの有無によらず扱える。
        Protect::Invalid | Protect::Unsupported(_) => assert!(![0x02, 0x04, 0x10, 0x20, 0x40].contains(&(value & !PAGE_GUARD))),
    }
    if guard && value & PAGE_NOCACHE != 0 {
        assert_eq!(protect(value), Protect::Invalid);
    }
    assert_eq!(protect(PAGE_GUARD), Protect::Invalid);
    assert_eq!(protect(PAGE_GUARD | 0x01), Protect::Invalid);
}

/// 決まった範囲は、含む番地と先頭・最後が合い、範囲の外からは次の範囲の先頭まで空く。確定の答えだけが権限を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn fixed_areas_partition() {
    let addr: u32 = kani::any();
    kani::assume(addr <= USER_LIMIT);
    match Fixed::at(addr) {
        Some(area) => {
            assert!(area.first() <= addr && addr <= area.last());
            assert_eq!(Fixed::at(area.first()), Some(area));
            assert_eq!(Fixed::at(area.last()), Some(area));
            assert!(area.first() % PAGE == 0 && (area.last() + 1) % PAGE == 0 && area.last() <= USER_LIMIT);
            let committed: bool = kani::any();
            let info = area.info(addr / PAGE * PAGE, PAGE, committed);
            assert_eq!(info.allocation, area.first());
            assert_eq!(info.state == MEM_COMMIT, committed);
            assert_eq!(info.protect != 0, committed);
        }
        None => {
            let next = next_fixed(addr);
            assert!(addr < next && next <= USER_LIMIT + 1);
            assert!(next > USER_LIMIT || Fixed::at(next).is_some_and(|area| area.first() == next));
            let between: u32 = kani::any();
            kani::assume(addr <= between && between < next);
            assert_eq!(Fixed::at(between), None);
        }
    }
}
