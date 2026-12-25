//! ベクタ化されたハンドラの答えの扱い。Windows との照合は guest/vectored.c の縦断試験。

/// 続けるのは -1 だけで、他の負の値も正の値も次へ進む。
#[kani::proof]
#[kani::unwind(1)]
fn only_minus_one_continues() {
    let answer: u32 = kani::any();
    assert_eq!(super::continues(answer), answer == 0xFFFF_FFFF);
}

/// 番号は使った範囲の外から出て範囲を広げるので、外した番号が後の登録を指すことは無い。
#[kani::proof]
#[kani::unwind(1)]
fn vectored_numbers_are_fresh() {
    let used = super::Numbers { lowest: kani::any(), next: kani::any() };
    kani::assume(used.lowest != 0 && used.lowest <= used.next);
    let place = if kani::any() { super::Place::First } else { super::Place::Last };
    if let Some((number, after)) = used.give(place) {
        assert!(number != 0 && !(used.lowest <= number && number < used.next));
        assert!(match place {
            super::Place::First => number < used.lowest,
            super::Place::Last => number >= used.next,
        });
        assert!(after.lowest != 0 && after.lowest <= used.lowest && used.next <= after.next);
        assert!(after.lowest <= number && number < after.next);
    }
}
