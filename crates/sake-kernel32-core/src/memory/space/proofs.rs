//! 決まった範囲の、全ての 32 ビットの値についての性質。Windows 実機との照合は guest/guard.c・guest/vquery.c の
//! 縦断試験。

use super::fixed::{Fixed, next_fixed};
use crate::boundary::USER_LIMIT;
use crate::memory::alloc::MEM_COMMIT;
use crate::memory::pages::PAGE;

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
