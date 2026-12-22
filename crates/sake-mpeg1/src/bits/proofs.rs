//! ビットの読み取りの Kani の証明。

use super::{Bits, PEEK_MOST};

/// 続きの `count` ビット (足りない所は 0) は、残り全体を一つの大きな二進数と見たときの桁である。
#[kani::proof]
#[kani::unwind(1)]
fn peek_is_the_bits() {
    let data: [u8; 5] = kani::any();
    let (len, used, count): (usize, u32, u32) = kani::any();
    kani::assume(len <= data.len() && used < 8 && 0 < count && count <= PEEK_MOST);
    let bits = Bits { rest: &data[..len], used };
    let [a, b, c, d, e] = data;
    let kept = |at: usize, byte: u8| if at < len { byte } else { 0 };
    let whole = u64::from_be_bytes([kept(0, a), kept(1, b), kept(2, c), kept(3, d), kept(4, e), 0, 0, 0]);
    assert!(u64::from(bits.peek(count)) == whole << used >> (64 - count));
    assert!(bits.peek(0) == 0);
}
