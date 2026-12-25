//! BSTR の置き方の、全ての長さとブロックについての性質。

use super::{block_of, byte_room, string_of};

/// 8 バイトの境のブロックに置いた BSTR は 8 で割って 4 余り、NULL にならず、その番地からブロックへ戻れる。任意のブロック。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_bstr_block() {
    let block: u32 = kani::any();
    kani::assume(block % 8 == 0);
    let string = string_of(block);
    assert_eq!(string % 8, 4);
    assert_eq!(block_of(string), Some(block));
    assert_eq!(block_of(0), None);
}

/// 置き場所の大きさは 32 ビットであふれず、中身と前の語と終わりの 0 が丁度入る。全てのバイトの長さ。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_bstr_byte_room() {
    let bytes: u32 = kani::any();
    match byte_room(bytes) {
        Some(size) => assert_eq!(u64::from(size), u64::from(bytes) + 6),
        None => assert!(bytes > 0xFFFF_FFEA),
    }
}
