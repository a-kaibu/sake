//! 番地の上のバイトの除き方の性質。

use super::Abi;

/// カーネルの untagged_addr (ビット 55 から符号を広げた値との論理積) と、任意の番地で同じ答え。
#[kani::proof]
#[kani::unwind(1)]
fn linux_untagged_addresses() {
    let at: u64 = kani::any();
    let extended = at.wrapping_shl(8).cast_signed().wrapping_shr(8).cast_unsigned();
    assert_eq!(Abi::Arm64.untagged(at), at & extended);
    assert_eq!(Abi::I386.untagged(at), at);
}
