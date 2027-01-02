//! 保たれる状態は x87 と SSE だけ。

use proptest::prelude::*;
use sake_winapi::step::Answer;

use super::get_enabled_xstate_features;

proptest! {
    /// 何度呼んでも同じ 64 ビットの印。
    #[test]
    fn only_the_legacy_state_is_enabled(_times in 0_u8..4) {
        prop_assert_eq!(get_enabled_xstate_features((), ())?, Answer::wide(None, 3));
    }
}
