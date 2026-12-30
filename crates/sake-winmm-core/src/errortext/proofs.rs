//! 文の切り詰めの性質。

use super::kept;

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
