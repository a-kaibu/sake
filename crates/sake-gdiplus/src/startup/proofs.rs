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
    // 状態の番号を並べて場合分けしない (番号が増えると、PR の試験が作らない Kani の組み立てだけが通らなくなる)。
    match admit(input, output) {
        Ok(status) => {
            let versions = (1..=3).contains(&input.version);
            let expected = if status == Status::Ok {
                versions && plain
            } else if status == Status::UnsupportedVersion {
                !versions && plain
            } else {
                status == Status::InvalidParameter && input.version == 1 && input.suppress_thread && !output
            };
            assert!(expected, "起動の構造だけでは起きない状態");
        }
        Err(_) => assert!(!plain),
    }
}
