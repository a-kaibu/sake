//! WM_SYSCOMMAND の番号の、任意の値についての性質。

use super::{Command, command};

/// 任意の wParam: 下位の 4 ビットは種類を変えず、閉じるのは 0xF060 から 0xF06F だけで、上位の語のある番号はシステムの番号でない。
#[kani::proof]
#[kani::unwind(1)]
fn user_system_command_kind() {
    let (wparam, low): (u32, u32) = kani::any();
    let kind = command(wparam);
    assert_eq!(kind, command(wparam ^ low & 0xF));
    assert_eq!(kind == Command::Close, (0xF060..=0xF06F).contains(&wparam));
    assert!(wparam <= 0xFFFF || kind == Command::Own);
    assert_eq!(kind == Command::Own, !(0xF000..=0xF18F).contains(&wparam));
}
