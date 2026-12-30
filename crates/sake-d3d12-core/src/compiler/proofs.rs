//! 入れ物の確かめと HRESULT の Kani の証明。

use super::{BlobAsk, Span, Total, blob_refused, chunk_end, failure, head, head_fits};

/// 全ての頭: 受ける頭は DXBC・版 1・言われた大きさのもので、位置の表は (32 ビットの計算のまま) 入れ物に収まる。
#[kani::proof]
#[kani::unwind(5)]
fn d3dcompiler_heads() {
    let words: [u32; 8] = kani::any();
    let size: u32 = kani::any();
    let good = words[0].to_le_bytes() == *b"DXBC" && words[5] == 1 && words[6] == size;
    match head(&words, size) {
        Some((count, first)) => {
            assert!(good && count == words[7] && first <= size);
            assert!(count >= 0x3FFF_FFF8 || u64::from(first) == 32 + 4 * u64::from(count));
        }
        None => assert!(!good || 32u32.wrapping_add(words[7].wrapping_mul(4)) > size),
    }
}

/// 全ての位置と大きさ: あふれない区画は、終わりが全体の大きさ + 1 までのときだけ受ける。あふれる区画は、終わりが自分の頭の中に
/// 戻るときだけ受け、その中身の大きさは必ず入れ物より大きい (写すときに見分けられる)。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_chunk_ends() {
    let (at, size, total): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(at >= 32 && total < 0xFFFF_FFF0);
    assert_eq!(head_fits(at, Total(total)), u64::from(at) + 8 <= u64::from(total));
    if head_fits(at, Total(total)) {
        let whole = u64::from(at) + 8 + u64::from(size);
        match chunk_end(Span { at, size }, Total(total)) {
            Some(end) if whole <= u64::from(u32::MAX) => assert!(u64::from(end) == whole && whole <= u64::from(total) + 1),
            Some(end) => assert!(end >= at && end < at + 8 && size > total),
            None => assert!(whole > u64::from(total) + 1),
        }
    }
}

/// 全ての大きさと出力先: NULL の出力先が先で、頭の 0x1F バイトを足して 32 ビットをあふれる大きさだけを、他に断る。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_blob_refusals() {
    let (size, out): (u32, u32) = (kani::any(), kani::any());
    match blob_refused(BlobAsk { size, out }) {
        Some(0x8876_086C) => assert!(out == 0),
        Some(answer) => assert!(answer == 0x8007_000E && out != 0 && size >= 0xFFFF_FFE1),
        None => assert!(out != 0 && size < 0xFFFF_FFE1),
    }
}

/// 全ての番号: Win32 のエラーの HRESULT は失敗で、下の 16 ビットが番号。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_error_results() {
    let error: u32 = kani::any();
    let result = failure(error);
    assert!(result.cast_signed() < 0 && result & 0xFFFF == error & 0xFFFF && result >> 16 == 0x8007);
}

/// 全ての IID: ID3DBlob が答えるのは IUnknown と自分の IID だけ。
#[kani::proof]
#[kani::unwind(17)]
fn d3dcompiler_blob_interfaces() {
    let wanted: [u8; 16] = kani::any();
    let unknown = [0, 0, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    let blob = [0x08, 0xFB, 0xA5, 0x8B, 0x95, 0x51, 0xE2, 0x40, 0xAC, 0x58, 0x0D, 0x98, 0x9C, 0x3A, 0x01, 0x02];
    assert_eq!(super::blob::answers(&wanted), wanted == unknown || wanted == blob);
}

/// 覚えた ID3DBlob は、覚えた番地で引いたときだけ、覚えたとおりの中身を答える。
#[kani::proof]
#[kani::unwind(2)]
fn d3dcompiler_blob_contents() {
    let (made, asked, data, size): (u32, u32, u32, u32) = kani::any();
    let mut blobs = super::blob::Blobs::default();
    blobs.adopt(made, super::blob::Blob { data, size });
    match blobs.blob(asked) {
        Ok(found) => assert!(asked == made && found.data == data && found.size == size),
        Err(_) => assert!(asked != made),
    }
}
