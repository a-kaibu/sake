//! 番号と宛先の選び方の全ての値。

use super::{Filter, Target};
use crate::changes::MessageRange;
use sake_winapi::args::Hwnd;

/// 実機の PeekMessageA で確認した番号の規則。閉区間への射影が元の番号と一致するかを
/// 調べ、両端の順で内側と外側を選ぶ。上限なしなら最大番号までとする。
#[kani::proof]
#[kani::unwind(1)]
fn user_message_filter() {
    let [first, last, number, hwnd, window]: [u32; 5] = kani::any();
    let upper = if last == 0 { u32::MAX } else { last };
    let inside = number.clamp(first.min(upper), first.max(upper)) == number;
    let selected = inside == (first <= upper);
    let accepts = |target| Filter::new(target, MessageRange { first, last }).accepts(Hwnd(hwnd), number);
    assert_eq!(accepts(Target::Any), selected);
    assert_eq!(accepts(Target::Thread), selected && hwnd == 0);
    assert_eq!(accepts(Target::Window(Hwnd(window))), selected && hwnd == window);
}
