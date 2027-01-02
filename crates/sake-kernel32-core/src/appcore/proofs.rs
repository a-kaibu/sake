//! 方針を聞くトークンの答え (`token`・`answer`) の、全ての 32 ビットのハンドルについての性質。Windows 実機との照合は
//! guest/crtthread.c の縦断試験。

use super::{answer, token};

/// 方針を書くのは三つの疑似トークンだけで、-4 と -6 に書く値は聞いた方針の値、-5 には 0。成功するのは -4 と -6 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn policy_answers_by_token() {
    let handle: u32 = kani::any();
    let signed = handle.cast_signed();
    let own: u32 = kani::any();
    match answer(token(handle), own) {
        Ok((written, returned)) => {
            assert!(handle == 0 || (-6..=-4).contains(&signed));
            assert_eq!(written, if handle == 0 { None } else if signed == -5 { Some(0) } else { Some(own) });
            assert_eq!(returned == 0, signed == -4 || signed == -6);
            assert_eq!(returned == 87, handle == 0);
            assert_eq!(returned == 0xD000_007C, signed == -5);
        }
        Err(_) => assert!(handle != 0 && !(-6..=-4).contains(&signed)),
    }
}
