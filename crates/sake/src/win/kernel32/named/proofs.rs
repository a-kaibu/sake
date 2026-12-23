//! 手動の指定の読み方。名前・権利・ハンドルの数と Windows 実機との照合は guest/syncex.c の縦断試験。

use kome::SignalMode;

use super::mode;

/// 0 でない BOOL は手動 (待ちで減らない合図)、0 は自動。
#[kani::proof]
#[kani::unwind(1)]
fn waitable_signal_mode() {
    let manual: u32 = kani::any();
    assert_eq!(matches!(mode(manual), SignalMode::Keep), manual != 0);
    assert_eq!(matches!(mode(manual), SignalMode::Consume), manual == 0);
}
