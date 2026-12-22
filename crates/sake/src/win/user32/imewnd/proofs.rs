//! 既定の IME のウィンドウを尋ねるスレッドの立場 (`standing`) と、そこへ送ったメッセージの答え (`control_answer`) の、全ての値に
//! ついての性質。Windows 実機との照合は guest/immwnd.c の縦断試験。

use super::{Standing, control_answer, standing};

/// ウィンドウを持つスレッドだけが既定の IME のウィンドウを持ち、NULL はプロセスがハンドルを渡す前だけ。答えるメッセージは
/// WM_IME_CONTROL の状態のウィンドウの開閉の二つだけで、どちらも 0。
#[kani::proof]
#[kani::unwind(1)]
fn user_ime_window() {
    let given: bool = kani::any();
    let alive: bool = kani::any();
    let got = standing(given, alive);
    assert_eq!(got == Standing::Alive, alive);
    assert_eq!(got == Standing::Before, !given && !alive);
    let [message, command, lparam]: [u32; 3] = kani::any();
    let measured = message == 0x283 && (command == 0x21 || command == 0x22) && lparam == 0;
    assert_eq!(control_answer(message, command, lparam), measured.then_some(0));
}
