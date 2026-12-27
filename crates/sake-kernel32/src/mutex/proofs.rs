//! CreateMutexEx の旗の読み方。持ち主・待ち・名前と Windows 実機との照合は guest/mutex.c・guest/syncex.c の縦断試験。

use sake::win::kernel32::mutex::Recipe;
use crate::mutex::flagged;

/// 旗は 0 と 1 だけを受け取り、1 なら作ったスレッドが持つ。
#[kani::proof]
#[kani::unwind(1)]
fn mutex_flags() {
    let flags: u32 = kani::any();
    match flagged(flags) {
        Some(Recipe::Mutex { held }) => assert_eq!(u32::from(held), flags),
        Some(_) => panic!("mutex でない種類"),
        None => assert!(flags > 1),
    }
}
