//! CreateMutexEx の旗の読み方と、ReleaseMutex の持った数の減らし方。持ち主・待ち・名前と Windows 実機との照合は guest/mutex.c・guest/syncex.c の縦断試験。

use super::{Recipe, flagged, released};
use crate::win::error::WinError;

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

/// 放せるのは持ち主だけで、一つ減り、最後の一つで持ち主が無くなる。
#[kani::proof]
#[kani::unwind(1)]
fn mutex_released() {
    let (owner, held, me): (Option<u32>, u32, u32) = (kani::any(), kani::any(), kani::any());
    match released((owner, held), me) {
        Err(error) => assert!(error == WinError::NOT_OWNER && owner != Some(me)),
        Ok(None) => assert!(owner == Some(me) && held == 0),
        Ok(Some((next, left))) => {
            assert!(owner == Some(me) && held - left == 1);
            assert_eq!(next, if held == 1 { None } else { owner });
        }
    }
}
