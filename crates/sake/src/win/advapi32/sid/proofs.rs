//! SID のバイトの並び (`sid_bytes`・`sid_len`) とトークンの所属 (`token_member`) の性質。ゲストのメモリの読み書きとヒープ、
//! Windows 実機との照合は guest/sidcheck.c の縦断試験。

use super::{sid_bytes, sid_len, sub_authority_at, token_member};

/// どの権限・数・部分でも、8 以下なら頭と部分を並べ、9 以上は断る。
#[kani::proof]
#[kani::unwind(41)]
fn advapi_sid_layout() {
    let authority: [u8; 6] = kani::any();
    let count: u8 = kani::any();
    let parts: [u32; 8] = kani::any();
    match sid_bytes(authority, count, parts) {
        None => assert!(count > 8),
        Some(bytes) => {
            assert!(count <= 8);
            assert_eq!(sid_len(count), 8 + 4 * usize::from(count));
            assert_eq!(bytes[0], 1);
            assert_eq!(bytes[1], count);
            assert_eq!(&bytes[2..8], &authority);
            let at: usize = kani::any();
            kani::assume(at < 8);
            assert_eq!(u32::from_le_bytes([bytes[8 + 4 * at], bytes[9 + 4 * at], bytes[10 + 4 * at], bytes[11 + 4 * at]]), parts[at]);
        }
    }
}

/// 上げていなければ Users に入り、Administrators と Power Users に入らず、他は断る。上げていれば Administrators に入り、他は断る。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_token_member() {
    let head: [u8; 8] = kani::any();
    let first: u32 = kani::any();
    let second: u32 = kani::any();
    let [revision, count, a0, a1, a2, a3, a4, a5] = head;
    let builtin = revision == 1 && count == 2 && a0 == 0 && a1 == 0 && a2 == 0 && a3 == 0 && a4 == 0 && a5 == 5 && first == 32;
    let elevated: bool = kani::any();
    match (token_member(head, first, second, elevated), elevated) {
        (Some(true), false) => assert!(builtin && second == 545),
        (Some(false), false) => assert!(builtin && (second == 544 || second == 547)),
        (None, false) => assert!(!builtin || !matches!(second, 544 | 545 | 547)),
        (Some(true), true) => assert!(builtin && second == 544),
        (Some(false), true) => unreachable!(),
        (None, true) => assert!(!builtin || second != 544),
    }
}

/// 部分の番地は [`sid_len`] の並びと同じく頭の 8 バイトの先に 4 バイトずつ並ぶ (部分の数までの全ての番号)。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_sub_authority() {
    let sid: u32 = kani::any();
    let index: u32 = kani::any();
    let offset = sub_authority_at(sid, index).wrapping_sub(sid);
    assert_eq!(offset, 8u32.wrapping_add(index.wrapping_mul(4)));
    if let Ok(count) = u8::try_from(index) {
        assert_eq!(usize::try_from(offset).unwrap(), sid_len(count));
    }
}
