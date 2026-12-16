//! DirectDraw の色のキーの検査。呼び出しとメモリ転送全体ではなく docs/proofs.tsv の範囲。

use super::blit::{self, Format, Plane, Transfer};

/// WAIT の有無、転送元・宛先の全指定、転送元のキーの有無と値。記録と同じ数値で照合する。
#[kani::proof]
fn ddraw_fast_key() {
    let flags = kani::any::<u32>() & 0x13;
    let key: Option<u32> = kani::any();
    let expected = match (flags & 3, key) {
        (0 | 3, _) => Ok(None),
        (1, Some(value)) => Ok(Some(value)),
        _ => Err(0x8007_0057),
    };
    assert_eq!(super::surface::fast_key(flags, key), expected);
}

/// DDRAW.KEY.BITS。上位バイトだけ違う画素を含む。行末の余白は書き換えない。
#[kani::proof]
#[kani::unwind(10)]
fn ddraw_key_bits() {
    let src: [u8; 8] = kani::any();
    let mut dst: [u8; 8] = kani::any();
    let mut expected = dst;
    let key: u32 = kani::any();
    if src[..4] != key.to_le_bytes() {
        expected[..4].copy_from_slice(&src[..4]);
    }
    let plane = Plane::surface(1, 1, Format::Rgb32).unwrap();
    let transfer = Transfer { from: plane.bounds(), to: plane.bounds(), key: Some(key) };
    blit::copy(&mut dst, plane, &src, plane, transfer, None).unwrap();
    assert_eq!(dst, expected);
}
