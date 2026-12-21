//! 名前の時刻の検査。表の動きは tests/files.rs の模型、Windows 実機との照合は guest/filetimes.c の縦断試験。

use super::Stamp;

/// 触れた時刻は、作った時刻と書いた時刻のどちらより前でもなく、そのどちらか。
#[kani::proof]
fn stamp_access_time() {
    let stamp = Stamp { created: kani::any(), written: kani::any(), number: kani::any() };
    let accessed = stamp.accessed();
    assert!(accessed >= stamp.created && accessed >= stamp.written);
    assert!(accessed == stamp.created || accessed == stamp.written);
}
