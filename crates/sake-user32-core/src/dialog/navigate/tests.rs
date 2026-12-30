//! 答えで決まる続きの性質の試験。

use proptest::prelude::*;

use super::{act, left_acts};
use crate::dialog::keyboard::Follow;
use crate::cases::User32Case;
use crate::dialog::fake::{DIALOG, Fake, OTHER, child};
use crate::testing::thread_of;
use sake_winapi::step::Halt;

proptest! {
    /// 活性でなくなるときに外すのは、フォーカスが直の子にあるときだけで、子ごとに二段。
    #[test]
    fn leaving_strips_only_when_the_focus_is_inside(count in 1_u32..5, at in 0_u32..5, outside: bool) {
        let mut fake = Fake::new(count);
        fake.focus = Some(if outside { OTHER } else { child(at.rem_euclid(count)) });
        let acts = left_acts(&fake, thread_of(1), DIALOG);
        prop_assert_eq!(acts.len(), if outside { 0 } else { usize::try_from(count).unwrap().saturating_mul(2) });
    }

    /// DM_GETDEFID の 0 でない答えは扱わず、0 なら続きは無い。
    #[test]
    fn a_default_id_answer_is_refused(answer: u32) {
        let mut fake = Fake::new(1);
        let turn = act(&mut fake, thread_of(1), Follow::Settled, answer);
        let wanted = if answer == 0 { Ok(Vec::new()) } else { Err(Halt::Refused(User32Case::DialogDefaultId.into())) };
        prop_assert_eq!(turn, wanted);
    }
}
