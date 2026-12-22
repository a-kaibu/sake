//! LoadStringW の出力の長さ。PE の探索・書き込み・最後のエラーは試験で扱う。

use super::{NonZeroU32, wide_count};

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

/// 共有の小さいアイコンの形: 四つの語のどれか一つでも違えば偽。
#[kani::proof]
#[kani::unwind(1)]
fn user_shared_small_icon() {
    let [kind, width, height, flags]: [u32; 4] = kani::any();
    let got = super::is_shared_small_icon(kind, [width, height], flags);
    assert!(got == (kind == 1 && width == 16 && height == 16 && flags == 0x8000));
}
