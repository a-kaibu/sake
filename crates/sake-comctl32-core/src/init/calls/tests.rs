//! 二度の登録を、登録した種類の和だけの素朴な記録と比べる性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::word::TRUE;

use super::{Registry, init_common_controls_ex};

/// INITCOMMONCONTROLSEX を置く番地。
const INIT: u32 = 0x1000;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// ビット 0 から 7 の種類だけなら、和を覚え、前にあった種類を混ぜた二度目だけが ERROR_CLASS_ALREADY_EXISTS。
    #[test]
    fn registering_twice_reports_the_class(calls in prop::collection::vec(0u32..0x100, 0..20)) {
        let mut registered = 0;
        for classes in calls {
            let mut memory: BTreeMap<u32, u8> = (INIT..).zip(8u32.to_le_bytes().into_iter().chain(classes.to_le_bytes())).collect();
            let before = registered;
            let answer = init_common_controls_ex(Registry { guest: Guest::sole(&mut memory), registered: &mut registered }, (Va::new(INIT),)).expect("読める");
            prop_assert_eq!(answer.value, TRUE);
            prop_assert_eq!(answer.error, (before & classes != 0).then_some(WinError::CLASS_ALREADY_EXISTS));
            prop_assert_eq!(registered, before | classes);
        }
    }
}
