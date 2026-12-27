use proptest::prelude::*;
use sake_isa::{Access, Cause, MemFault};

use super::{Side, WinError};

/// 数から作ったエラーは、その番号と名前の付いた値に一致する。
#[test]
fn codes_keep_their_number() {
    assert_eq!(WinError::code::<87>(), WinError::INVALID_PARAMETER);
    assert_eq!(WinError::code::<0x8000_0002>().number(), 0x8000_0002);
    assert_eq!(WinError::NULL_OUTPUT.number(), 998);
}

proptest! {
    /// 触れられなかったバッファの値は番地にも読み書きにもよらず、見張りのページは受け取り先でだけ別の値になる。
    #[test]
    fn an_untouchable_buffer_is_told_by_its_side(addr in any::<u32>(), access in prop::sample::select(vec![Access::Read, Access::Write]), cause in prop::sample::select(vec![Cause::Guard, Cause::NotPresent, Cause::Protection])) {
        let fault = MemFault { addr, access, cause };
        prop_assert_eq!(WinError::of_buffer(fault, Side::In).number(), 1784);
        let told = if cause == Cause::Guard { 0x8000_0001 } else { 998 };
        prop_assert_eq!(WinError::of_buffer(fault, Side::Out).number(), told);
        prop_assert_eq!(WinError::of_buffer(fault, Side::Caught).number(), told);
        // 番号から作るエラーは、バッファのエラーにならない。
        prop_assert!([Side::In, Side::Out, Side::Caught].iter().all(|side| WinError::of_buffer(fault, *side) != WinError::code::<87>()));
    }
}
