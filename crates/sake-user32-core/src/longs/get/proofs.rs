//! ウィンドウの値の番号の分け方の、全ての入力についての性質。Windows 実機との照合は guest/desktopwin.c の縦断試験。

/// GWL_STYLE と GWL_EXSTYLE だけを答え、他の全ての番号は測っていない。
#[kani::proof]
#[kani::unwind(1)]
fn user_desktop_longs() {
    let index: u32 = kani::any();
    match super::desktop_long(index) {
        Some(value) => {
            assert!(index == 0xFFFF_FFF0 || index == 0xFFFF_FFEC);
            assert_eq!(value, if index == 0xFFFF_FFF0 { 0x9600_0000 } else { 0 });
        }
        None => assert!(index != 0xFFFF_FFF0 && index != 0xFFFF_FFEC),
    }
}

/// GetWindowLongA・SetWindowLongA: 名前のある番号は決して追加のバイトとして断らず、コントロールの他の番号だけを断る。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_extra_bytes() {
    let index: u32 = kani::any();
    let control: bool = kani::any();
    let named = [-4i32, -6, -8, -12, -16, -20, -21];
    let is_named = index == named[0].cast_unsigned() || index == named[1].cast_unsigned() || index == named[2].cast_unsigned()
        || index == named[3].cast_unsigned() || index == named[4].cast_unsigned() || index == named[5].cast_unsigned() || index == named[6].cast_unsigned();
    assert_eq!(super::control_extra_bytes(index, control), control && !is_named);
}
