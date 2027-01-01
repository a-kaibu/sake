//! 触れられなかったことから作る例外の性質。

use proptest::prelude::*;
use sake_isa::{Access, Cause, MemFault};

use super::{Detail, Exception, Touch, Violation, access_violation, violation};
use crate::error::{STATUS_ACCESS_VIOLATION, STATUS_GUARD_PAGE_VIOLATION};

proptest! {
    /// 見張りだけが別の番号になり、番地と触れ方は触れた通りに載る。
    #[test]
    fn a_fault_names_its_address_and_access(eip: u32, addr: u32) {
        for (access, touch) in [(Access::Read, Touch::Read), (Access::Write, Touch::Write), (Access::Execute, Touch::Execute)] {
            let detail = Detail::Access(Violation { addr, access: touch });
            let raised = |cause| access_violation(eip, MemFault { addr, access, cause });
            prop_assert_eq!(raised(Cause::Guard), Exception { code: STATUS_GUARD_PAGE_VIOLATION, eip, detail });
            for cause in [Cause::NotPresent, Cause::Protection] {
                prop_assert_eq!(raised(cause), Exception { code: STATUS_ACCESS_VIOLATION, eip, detail });
            }
            prop_assert_eq!(violation(eip, Violation { addr, access: touch }), raised(Cause::NotPresent));
        }
    }
}
