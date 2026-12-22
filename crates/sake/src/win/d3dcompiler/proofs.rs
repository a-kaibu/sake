//! ID3DBlob の照会。ゲストのメモリとヒープは範囲外 (guest/d3dparts.golden)。

use super::blob::answers;

/// 全ての IID: ID3DBlob が答えるのは IUnknown と自分の IID だけ。
#[kani::proof]
#[kani::unwind(17)]
fn d3dcompiler_blob_interfaces() {
    let wanted: [u8; 16] = kani::any();
    let unknown = [0, 0, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    let blob = [0x08, 0xFB, 0xA5, 0x8B, 0x95, 0x51, 0xE2, 0x40, 0xAC, 0x58, 0x0D, 0x98, 0x9C, 0x3A, 0x01, 0x02];
    assert_eq!(answers(&wanted), wanted == unknown || wanted == blob);
}
