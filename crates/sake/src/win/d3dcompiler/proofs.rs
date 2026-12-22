//! シェーダーの入れ物を確かめる計算と、部品の番号・剥がす旗。ゲストのメモリとヒープは範囲外 (guest/d3dparts.golden・
//! d3dstrip.golden・d3dbox.golden)。

use crate::guest::Va;
use crate::win::ole32::com::Counted;

use super::api::blob_refused;
use super::blob::{Blob, answers};
use super::container::{chunk_end, head, head_fits};
use super::part::{Part, part, settable, stripped};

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
    assert_eq!(head_fits(at, total), u64::from(at) + 8 <= u64::from(total));
    if head_fits(at, total) {
        let whole = u64::from(at) + 8 + u64::from(size);
        match chunk_end(at, size, total) {
            Some(end) if whole <= u64::from(u32::MAX) => assert!(u64::from(end) == whole && whole <= u64::from(total) + 1),
            Some(end) => assert!(end >= at && end < at + 8 && size > total),
            None => assert!(whole > u64::from(total) + 1),
        }
    }
}

/// 全ての番号: 部品は 17 個だけで、置けるのはそのうちの、中身をそのまま渡す二つだけ。
#[kani::proof]
#[kani::unwind(5)]
fn d3dcompiler_part_numbers() {
    let number: u32 = kani::any();
    let known = part(number);
    assert_eq!(known.is_some(), number <= 12 || (0x8000..=0x8003).contains(&number));
    match (settable(number), known) {
        (Some(tag), Some(Part::Raw(raw))) => assert!((number == 10 || number == 12) && tag == raw),
        (None, _) => assert!(number != 10 && number != 12),
        _ => unreachable!(),
    }
}

/// 全ての旗と印: 剥がすのは下の五つの旗だけで、一つの印を剥がす旗は多くても一つ。
#[kani::proof]
#[kani::unwind(5)]
fn d3dcompiler_strip_flags() {
    let (flags, tag): (u32, [u8; 4]) = (kani::any(), kani::any());
    let gone = stripped(flags, tag);
    assert_eq!(gone, stripped(flags & 0x1F, tag));
    assert!(!stripped(0, tag));
    if gone && flags.is_power_of_two() {
        assert!(!stripped(!flags, tag));
    }
}

/// 全ての IID: ID3DBlob が答えるのは IUnknown と自分の IID だけ。
#[kani::proof]
#[kani::unwind(17)]
fn d3dcompiler_blob_interfaces() {
    let wanted: [u8; 16] = kani::any();
    let unknown = [0, 0, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    let blob = [0x08, 0xFB, 0xA5, 0x8B, 0x95, 0x51, 0xE2, 0x40, 0xAC, 0x58, 0x0D, 0x98, 0x9C, 0x3A, 0x01, 0x02];
    assert_eq!(answers(&wanted), wanted == unknown || wanted == blob);
}

/// 全ての大きさと出力先: NULL の出力先が先で、頭の 0x1F バイトを足して 32 ビットをあふれる大きさだけを、他に断る。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_blob_refusals() {
    let (size, out): (u32, u32) = (kani::any(), kani::any());
    match blob_refused(size, Va::new(out)) {
        Some(0x8876_086C) => assert!(out == 0),
        Some(answer) => assert!(answer == 0x8007_000E && out != 0 && size >= 0xFFFF_FFE1),
        None => assert!(out != 0 && size < 0xFFFF_FFE1),
    }
}

/// 覚えた ID3DBlob は、覚えた番地で引いたときだけ、覚えたとおりの中身の番地と大きさを答える。
#[kani::proof]
#[kani::unwind(2)]
fn d3dcompiler_blob_contents() {
    let (made, asked, data, size): (u32, u32, u32, u32) = kani::any();
    let mut blobs = Counted::default();
    blobs.counted_insert(made, Blob { data, size });
    match blobs.counted_value(asked) {
        Some(found) => assert!(asked == made && found.data == data && found.size == size),
        None => assert!(asked != made),
    }
}
