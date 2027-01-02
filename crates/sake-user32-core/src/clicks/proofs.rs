//! 取り出す入力の判断の、任意の値についての性質。

use super::{AfterHit, Looked, Target, after_hit, clears_error, within_double_click};
use crate::bits::Times;
use crate::fixed::DOUBLE_CLICK_TIME;
use crate::hit::answer::Hit;
use crate::input::Kind;
use crate::retrieving::Taken;

/// 最後のエラーを 0 にするのは、取り除いた WM_CHAR か登録したメッセージだけ。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_removed_char() {
    let message: u32 = kani::any();
    let taken = if kani::any() { Taken::Removed } else { Taken::Left };
    let got = clears_error(message, taken);
    assert_eq!(got, taken == Taken::Removed && (message == 0x102 || message >> 14 == 3));
}

/// 任意の時刻: 二度押しと数えるのは、最初の押しから 500 ミリ秒までだけ (時刻が回っても同じ)。
#[kani::proof]
#[kani::unwind(1)]
fn user_double_click_time() {
    let (first, after): (u32, u32) = kani::any();
    assert_eq!(DOUBLE_CLICK_TIME, 500);
    assert_eq!(within_double_click(Times { first, second: first.wrapping_add(after) }), after < 501);
}

/// 任意の当たり: 残して見るときはカーソルを決めず、下へ通す当たりは終える。
#[kani::proof]
#[kani::unwind(1)]
fn user_after_hit() {
    let button = kani::any::<bool>().then_some((sake_host::Button::Left, kani::any()));
    let looked = Looked {
        kind: Kind::Mouse { button, captured: kani::any() },
        hit: Hit::of(kani::any()),
        taken: if kani::any() { Taken::Removed } else { Taken::Left },
        target: if kani::any() { Target::Active } else { Target::Other },
    };
    let Ok(next) = after_hit(looked) else {
        panic!("マウスの当たりは確かめる")
    };
    if looked.taken == Taken::Left {
        assert!(matches!(next, AfterHit::Peek | AfterHit::Finish));
    }
    if looked.hit == Hit::Transparent {
        assert_eq!(next, AfterHit::Finish);
    }
}
