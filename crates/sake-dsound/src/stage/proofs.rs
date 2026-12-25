//! 装置の段 (`before_initialize`・`initialized`) の性質。Windows 実機との照合は guest/comdsound.c の縦断試験。

use super::{Stage, before_initialize, initialized};

/// 作ったままなら Initialize を要る方法は DSERR_UNINITIALIZED で、Initialize が DS_OK で済ませる。済ませた装置は方法を拒まず、
/// Initialize は DSERR_ALREADYINITIALIZED で段を変えない。
#[kani::proof]
#[kani::unwind(1)]
fn dsound_stage() {
    assert_eq!(before_initialize(Stage::Fresh), Some(0x8878_00AA));
    assert_eq!(before_initialize(Stage::Ready), None);
    assert_eq!(initialized(Stage::Fresh), (Stage::Ready, 0));
    assert_eq!(initialized(Stage::Ready), (Stage::Ready, 0x8878_0082));
}
