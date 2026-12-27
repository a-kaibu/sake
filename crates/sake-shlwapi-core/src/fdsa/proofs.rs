//! FDSA の規則の、任意の構造体と引数についての性質。Windows 実機との照合は guest/shlmisc.c の縦断試験。

use super::{Array, Insert, Start, started};

/// 任意の構造体。
fn any_array() -> Array {
    Array::from_bytes(kani::any())
}

/// 構造体の 16 バイトは読み書きで変わらない。
#[kani::proof]
#[kani::unwind(17)]
fn fdsa_round_trip() {
    let bytes: [u8; 16] = kani::any();
    assert!(Array::from_bytes(bytes).bytes() == bytes);
}

/// 入れる番号は 0 以上で数以下、入れた後の持てる数は数より多い。伸ばすのは一杯のときだけで、ちょうど伸ばす数だけ。
#[kani::proof]
#[kani::unwind(1)]
fn fdsa_inserts() {
    let array = any_array();
    let index: i32 = kani::any();
    match array.insert(index) {
        Some(Insert::At { index: place, capacity }) => {
            assert!(0 <= place && place <= array.count && array.count < capacity);
            assert!(place == index || (index > array.count && place == array.count));
            assert!(capacity == array.capacity || (array.count == array.capacity && capacity - array.capacity == i32::from(array.grow)));
            // 掛け算の比べは数が 12 ビットの範囲の全てで確かめる。
            if array.count < 4096
                && let (Some(from), Some(to)) = (array.offset(place), array.offset(array.count))
            {
                assert!(from <= to);
            }
        }
        Some(Insert::Refused) => assert!(index < 0 || array.count < 0 || (array.count == array.capacity && array.grow == 0)),
        None => assert!(index >= 0 && array.count >= 0 && (array.count > array.capacity || array.capacity > i32::MAX - 255)),
    }
}

/// 消せる番号は数の内で、数は負にならない。
#[kani::proof]
#[kani::unwind(1)]
fn fdsa_deletes() {
    let array = any_array();
    let index: i32 = kani::any();
    if array.holds(index) {
        assert!(array.count >= 1 && index <= array.count - 1);
    } else {
        assert!(index < 0 || index >= array.count);
    }
}

/// 始めた構造体は空で、伸ばす数が 1 以下ならいつも始まる。0 で埋める大きさは配列の大きさを越えない。
#[kani::proof]
#[kani::unwind(1)]
fn fdsa_starts() {
    // 割り算と掛け算は 8 ビットの範囲の全ての組で確かめる。
    let size = i32::from(kani::any::<i8>());
    let grow = i32::from(kani::any::<i8>());
    let count = i32::from(kani::any::<i8>());
    let items: u32 = kani::any();
    match started(Start { size, grow, items, count }) {
        Some((array, zeroed)) => {
            assert!(array.count == 0 && array.items == items && array.capacity == count && array.flags == 0 && array.rest == 0);
            assert!(i32::from(array.grow) == grow.max(1) && array.size == size as u8);
            match zeroed {
                Some(bytes) => assert!(if items == 0 { bytes == 0 } else { i64::from(bytes) == i64::from(size) * i64::from(count) }),
                None => assert!(items != 0 && size * count < 0),
            }
        }
        None => assert!(grow > 1 && count % grow != 0),
    }
}
