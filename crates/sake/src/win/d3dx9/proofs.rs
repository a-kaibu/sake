//! ID3DXBuffer の中身の番地と大きさ。ゲストのメモリとヒープは範囲外 (guest/asmps10.golden)。

use super::Blob;

/// 全ての番地と長さ: 32 ビットに収まる長さはそのまま番地と大きさになり、収まらない長さだけを拒む。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_blob_answers() {
    let (data, len): (u32, usize) = (kani::any(), kani::any());
    match Blob::holding(data, len) {
        Some(Blob { data: pointer, size }) => assert_eq!((pointer, size as usize), (data, len)),
        None => assert!(len > u32::MAX as usize),
    }
}
