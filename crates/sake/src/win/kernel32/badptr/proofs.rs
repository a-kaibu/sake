//! 試す範囲の証明 (`asked`)。ゲストのメモリに触れる所は guest/badptr.c の縦断試験。

use super::{Asked, asked};

/// どの番地と長さでも、触れる範囲は番地の空間に収まり、0 バイトだけが何にも触れない。
#[kani::proof]
#[kani::unwind(1)]
fn bad_pointer_spans() {
    let (at, bytes): (u32, u32) = (kani::any(), kani::any());
    let end = u64::from(at) + u64::from(bytes);
    match asked(at, bytes) {
        Asked::Nothing => assert!(bytes == 0),
        Asked::Wraps => assert!(end > 0x1_0000_0000),
        Asked::Bytes(asked) => assert!(asked == bytes && bytes > 0 && end <= 0x1_0000_0000),
    }
}
