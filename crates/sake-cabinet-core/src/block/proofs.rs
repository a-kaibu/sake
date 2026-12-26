//! [`super`] の証明。

use super::{checksum, packed, sum_matches, unpacked};

/// 7 バイトまでの検査の数は、4 バイトの語と、上から詰めた余りの排他的論理和。
#[kani::proof]
#[kani::unwind(3)]
fn checksum_folds_the_tail_from_the_top() {
    let bytes: [u8; 7] = kani::any();
    let seed: u32 = kani::any();
    let [a, b, c, d, e, f, g] = bytes;
    assert_eq!(checksum(&bytes, seed), seed ^ u32::from_le_bytes([a, b, c, d]) ^ u32::from_be_bytes([0, e, f, g]));
    assert_eq!(checksum(&bytes[..6], seed), seed ^ u32::from_le_bytes([a, b, c, d]) ^ u32::from_be_bytes([0, 0, e, f]));
}

/// 見出しはどの長さでも落ちずに読め、検査の数が 0 のブロックは受ける。
#[kani::proof]
#[kani::unwind(6)]
fn a_block_header_of_any_length_is_read() {
    let bytes: [u8; 8] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= bytes.len());
    let header = &bytes[..length];
    assert_eq!(packed(header).is_some(), length >= 6);
    assert_eq!(unpacked(header).is_some(), length >= 8);
    if length < 4 {
        assert!(!sum_matches(header, &[]));
    } else if header.starts_with(&[0; 4]) {
        assert!(sum_matches(header, &[]));
    }
}
