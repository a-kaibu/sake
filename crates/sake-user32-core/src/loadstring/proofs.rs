//! `LoadStringW` の出力の長さ。PE の探索・書き込み・最後のエラーは試験で扱う。

use core::num::NonZeroU32;

use super::wide_count;

/// 16 ビットの RT_STRING の長さと、全ての正の i32 容量で、最大の入る接頭辞と終端の余地。
#[kani::proof]
#[kani::unwind(1)]
fn user_load_string_w_count() {
    let len: u16 = kani::any();
    let capacity: i32 = kani::any();
    kani::assume(capacity > 0);
    let capacity = capacity.cast_unsigned();
    let count = wide_count(usize::from(len), NonZeroU32::new(capacity).unwrap());
    assert!(count < capacity);
    assert!(count <= u32::from(len));
    assert!(count == u32::from(len) || count + 1 == capacity);
}
