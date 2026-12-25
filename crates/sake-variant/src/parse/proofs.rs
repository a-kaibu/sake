//! 桁の入れ物の性質。Windows 実機との照合は guest/varparse.c などの縦断試験。

use super::Store;

/// 任意の四つの桁と点の位置と 3 までの入る桁の数で、入れた数は入る数まで、cDig は 1 以上で書く桁の数まで、cDig の最後の桁は 0 でない (一つだけの 0 を除く)。
#[kani::proof]
#[kani::unwind(6)]
fn oleaut_parse_store() {
    let room: usize = kani::any();
    kani::assume(room <= 3);
    let point: usize = kani::any();
    let mut store = Store { room, ..Store::default() };
    for index in 0..4 {
        let digit: u8 = kani::any();
        kani::assume(digit <= 9);
        store.push(digit, index >= point);
    }
    assert!(store.digits.len() <= room);
    let (digits, count, _) = store.finish();
    let count = count as usize;
    assert!(count >= 1 && count <= digits.len());
    assert!(count == 1 || digits[count - 1] != 0);
    assert!(digits[count..].iter().all(|&digit| digit == 0));
}
