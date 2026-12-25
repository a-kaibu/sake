//! `PAGE_*` と `MEM_*` の値の解釈 (`protect`・`alloc_kind`) と上から探す空きの先頭 (`top_of_gap`) の、全ての 32 ビットの値についての性質。Windows 実機との照合は
//! guest/guard.c・guest/vquery.c・guest/valloctop.c の縦断試験。

use super::fixed::{Fixed, next_fixed};
use super::{AllocKind, Kind, MEM_COMMIT, MEM_RESERVE, MEM_TOP_DOWN, PAGE_GUARD, PAGE_NOCACHE, PageProtect, Protect, Protection, Side, USER_LIMIT, alloc_kind, protect, top_of_gap};
use crate::guest::{GRANULE, PAGE};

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

/// 扱える種類は、種類と探し方から元の値へ戻る。MEM_COMMIT・MEM_RESERVE・MEM_TOP_DOWN だけの値は、確保の種類が
/// 一つも無いときに限って無効で、扱わない値にはならない。
#[kani::proof]
#[kani::unwind(1)]
fn alloc_kinds_keep_every_bit() {
    let value: u32 = kani::any();
    let known = MEM_COMMIT | MEM_RESERVE | MEM_TOP_DOWN;
    match alloc_kind(value) {
        Kind::Valid(kind, side) => {
            let kinds = match kind {
                AllocKind::Reserve => MEM_RESERVE,
                AllocKind::Commit => MEM_COMMIT,
                AllocKind::ReserveCommit => MEM_COMMIT | MEM_RESERVE,
            };
            let sides = match side {
                Side::Low => 0,
                Side::High => MEM_TOP_DOWN,
            };
            assert_eq!(kinds | sides, value);
        }
        Kind::Invalid => assert!(value & !known != 0 || value & (MEM_COMMIT | MEM_RESERVE) == 0),
        Kind::Unsupported(_) => assert!(value & !known != 0),
    }
}

/// 答えは空きの中に収まる 64 KiB の倍数で、それより 64 KiB 高い先頭は収まらない。答えが無ければ、空きの中のどの
/// 64 KiB の倍数から始めても収まらない。
#[kani::proof]
#[kani::unwind(1)]
fn top_of_gap_is_the_highest_fit() {
    let (start, end, len): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let other: u32 = kani::any();
    let fits = |base: u32| base & (GRANULE - 1) == 0 && base >= start && u64::from(base) + u64::from(len) <= u64::from(end);
    match top_of_gap(start, end, len) {
        Some(base) => {
            assert!(fits(base));
            assert!(!fits(other) || other <= base);
        }
        None => assert!(!fits(other)),
    }
}
