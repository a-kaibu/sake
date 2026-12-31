use proptest::prelude::*;
use sake_winapi::error::WinError;

use super::{error_after_enumeration, version_failure};
use crate::object::Edition;

proptest! {
    /// 列挙の後の最後のエラーと版の失敗は、世代だけで決まる。
    #[test]
    fn each_edition_answers_on_its_own(classic: bool, version in 0_u32..0x1000) {
        let edition = if classic { Edition::Classic } else { Edition::Eight };
        let wanted = if classic { WinError::SUCCESS } else { WinError::INSUFFICIENT_BUFFER };
        prop_assert_eq!(error_after_enumeration(edition), wanted);
        let newest = if classic { 0x0700 } else { 0x0800 };
        if version > newest {
            prop_assert_eq!(version_failure(edition, version), Some(0x8007_047E));
        }
    }
}
