//! IsDialogMessage の性質の試験。

use proptest::prelude::*;
use sake_winapi::guest::Va;
use sake_winapi::portable::MsgAt;
use sake_winapi::step::{Operation, Step};

use super::IsDialogMessageA;
use crate::dialog::fake::{DIALOG, Fake, OTHER, child, msg};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// ダイアログとその子でない宛先のメッセージは頼まず、子への入力でないメッセージは配る。
    #[test]
    fn a_message_for_another_window_is_left(count in 1_u32..4, at in 0_u32..4, outside: bool) {
        let mut fake = Fake::new(count);
        let target = if outside { OTHER } else { child(at.rem_euclid(count)) };
        let turn = fake.pressing(Va::new(0x1000), msg(target, 0x000F), |state| IsDialogMessageA::start(state, (DIALOG, MsgAt::narrow(Va::new(0x1000)))));
        prop_assert_eq!(matches!(turn.unwrap(), Step::Ask(..)), !outside);
    }
}
