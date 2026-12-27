//! WAVEHDR の旗の移りと MMTIME の位置の性質。

use super::{DONE, IN_QUEUE, PREPARED, Position, Turn};

/// 移りは決まった旗だけを変える。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_wave_header_turns() {
    let before: u32 = kani::any();
    let returned = Turn::Returned.flags(before);
    assert!(returned & DONE != 0 && returned & IN_QUEUE == 0 && returned & !(DONE | IN_QUEUE) == before & !(DONE | IN_QUEUE));
    let unprepared = Turn::Unprepared.flags(before);
    assert!(unprepared & PREPARED == 0 && unprepared | PREPARED == before | PREPARED);
    let queued = Turn::Queued.flags(before);
    assert!(queued & IN_QUEUE != 0 && queued & DONE == 0 && queued & !(DONE | IN_QUEUE) == before & !(DONE | IN_QUEUE));
}

/// バイトとミリ秒の頼みはバイトで、フレームの頼みはフレームで、下の 32 ビットを答える。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_wave_position() {
    let position = Position { bytes: kani::any(), block: kani::any() };
    let kind: u32 = kani::any();
    let low = |value: u64| u32::try_from(value % (1 << 32)).unwrap();
    match position.read(kind) {
        Some(reading) if reading.kind == 4 => assert!((kind == 4 || kind == 1) && reading.value == low(position.bytes)),
        Some(reading) => assert!(kind == 2 && reading.kind == 2 && position.block != 0),
        None => assert!(!matches!(kind, 1 | 4) && (kind != 2 || position.block == 0)),
    }
}
