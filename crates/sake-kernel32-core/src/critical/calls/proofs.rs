//! クリティカルセクションの、起こす合図の待機の結果の性質。

use sake_winapi::wait::Woken;

use super::handed;

/// 起こす合図を待った結果は、合図のときだけ戻る (合図で 0 を返し、他は止める)。
#[kani::proof]
#[kani::unwind(33)]
fn section_wake_handed() {
    let index: u32 = kani::any();
    let (woken, signaled) = match kani::any::<u8>() % 5 {
        0 => (Woken::Signaled(index), true),
        1 => (Woken::All, false),
        2 => (Woken::TimedOut, false),
        3 => (Woken::Alerted, false),
        _ => (Woken::Refused, false),
    };
    assert_eq!(handed(woken), signaled);
}
