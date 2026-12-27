//! 起動の構造の答え (`admit`) の、全ての欄の値についての性質。Windows 実機との照合は
//! guest/gdipstart.c の縦断試験。

use super::{Input, Status, admit};

/// 起動するのは版 1 から 3 だけで、呼び戻しも裏のスレッドの抑えも無いとき。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_admission() {
    let input = Input { version: kani::any(), callback: kani::any(), suppress_thread: kani::any() };
    let output: bool = kani::any();
    let plain = input.callback == 0 && !input.suppress_thread;
    match admit(input, output) {
        Ok(Status::Ok) => assert!((1..=3).contains(&input.version) && plain),
        Ok(Status::UnsupportedVersion) => assert!(!(1..=3).contains(&input.version) && plain),
        Ok(Status::InvalidParameter) => assert!(input.version == 1 && input.suppress_thread && !output),
        Ok(Status::GenericError | Status::OutOfMemory | Status::ObjectBusy | Status::InsufficientBuffer | Status::NotImplemented | Status::Win32Error | Status::WrongState | Status::FileNotFound | Status::ValueOverflow | Status::FontFamilyNotFound | Status::NotTrueTypeFont | Status::NotInitialized) => panic!("起動の構造だけでは起きない状態"),
        Err(_) => assert!(!plain),
    }
}
