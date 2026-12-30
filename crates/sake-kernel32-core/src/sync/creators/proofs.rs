//! 名前付きの同期オブジェクトの旗の読み方。持ち主・待ち・名前と Windows 実機との照合は guest/mutex.c・guest/syncex.c・
//! guest/resetevent.c の縦断試験。

use kome::SignalMode;

use super::{event_flags as event, mutex_flags as mutex};
use crate::sync::named::Recipe;

/// イベントの旗は 0 から 3 だけを受け取り、1 が手動、2 が初めの合図。
#[kani::proof]
#[kani::unwind(1)]
fn event_flags() {
    let flags: u32 = kani::any();
    match event(flags) {
        Some(Recipe::Event { mode, set }) => {
            assert!(flags <= 3);
            assert_eq!(matches!(mode, SignalMode::Keep), flags % 2 == 1);
            assert_eq!(set, flags >= 2);
        }
        Some(_) => panic!("イベントでない種類"),
        None => assert!(flags > 3),
    }
}

/// mutex の旗は 0 と 1 だけを受け取り、1 なら作ったスレッドが持つ。
#[kani::proof]
#[kani::unwind(1)]
fn mutex_flags() {
    let flags: u32 = kani::any();
    match mutex(flags) {
        Some(Recipe::Mutex { held }) => assert_eq!(u32::from(held), flags),
        Some(_) => panic!("mutex でない種類"),
        None => assert!(flags > 1),
    }
}
