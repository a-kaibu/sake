//! 文の番号・装置の数・音の大きさの性質。

use super::errortext::{kept, mci_code};
use super::volume::Volume;

/// 文を引く番号はいつも 16 ビットに収まる。装置の番号の付いた番号は、下の 16 ビットに依らず同じ駆動の誤りになる。
#[kani::proof]
#[kani::unwind(1)]
fn mci_error_codes_stay_in_the_table() {
    let error: u32 = kani::any();
    let code = mci_code(error);
    assert!(code <= 0xFFFF);
    assert_eq!(code, if error <= 0xFFFF { error } else { 0x116 });
}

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

/// 写す文は文より長くなく、終わりの 0 と合わせて入れ物に収まり、収まる文は切らない。
#[kani::proof]
#[kani::unwind(1)]
fn wave_text_keeps() {
    let (len, room): (usize, u32) = (kani::any(), kani::any());
    let keep = kept(len, room);
    let space = usize::try_from(room).unwrap();
    assert!(keep <= len);
    assert!(room == 0 || keep < space);
    assert!(room == 0 || len >= space || keep == len);
    assert!(keep == len || room == 0 || keep == space - 1);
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
