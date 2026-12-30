//! 装置の数・音の大きさの性質。

use super::volume::Volume;

/// 装置の数を尋ねたのが初めてかは、数えてもおらず装置を開いてもいないときだけ真で、尋ねた後は偽。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_first_count() {
    let (mut counted, next): (bool, u32) = (kani::any(), kani::any());
    let before = counted;
    assert_eq!(super::first_count(&mut counted, next), !before && next == 0);
    assert!(counted);
    assert!(!super::first_count(&mut counted, next));
}

/// 音の大きさは語と行き来して変わらず、下の 16 ビットが左で、ミキサーの値は左右の大きい方。
#[kani::proof]
#[kani::unwind(1)]
fn wave_volume_words() {
    let word: u32 = kani::any();
    let volume = Volume::of(word);
    assert_eq!(volume.word(), word);
    let (left, right) = (word & 0xFFFF, word >> 16);
    let loudest = u32::from(volume.loudest());
    assert!(loudest >= left && loudest >= right && (loudest == left || loudest == right));
    let level: u16 = kani::any();
    let even = Volume::even(level);
    assert_eq!(even.loudest(), level);
    assert_eq!(even.word(), u32::from(level) * 0x1_0001);
}
