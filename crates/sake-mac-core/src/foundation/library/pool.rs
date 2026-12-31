//! `NSAutoreleasePool`: 作ると libobjc の待ち行列を一つ始め、手放すとその待ち行列のものを手放して自分を返す。
//!
//! 始めた印は、インスタンスの `isa` の後の欄に置く。

use crate::objc::Methods;
use crate::objc::library::{Call, Code};

/// libobjc の `objc_autoreleasePoolPush` と `objc_autoreleasePoolPop` の番地。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pools {
    /// `objc_autoreleasePoolPush`
    pub push: u64,
    /// `objc_autoreleasePoolPop`
    pub pop: u64,
}

/// `code` に `-init`・`-release`・`-drain` を置き、インスタンスメソッドの表を返す。
pub(super) fn methods(code: &mut Code, pools: Pools) -> Methods {
    let init = code.begin();
    // push rbx ; mov rbx, rdi ; call push ; mov [rbx+8], rax ; mov rax, rbx ; pop rbx ; ret
    code.put(&[0x53, 0x48, 0x89, 0xFB]);
    code.call(pools.push);
    code.put(&[0x48, 0x89, 0x43, 0x08, 0x48, 0x89, 0xD8, 0x5B, 0xC3]);
    let drain = code.begin();
    // push rbx ; mov rbx, rdi ; mov rdi, [rbx+8] ; call pop ; mov rdi, rbx ; ホストに返させる ; pop rbx ; ret
    code.put(&[0x53, 0x48, 0x89, 0xFB, 0x48, 0x8B, 0x7B, 0x08]);
    code.call(pools.pop);
    code.put(&[0x48, 0x89, 0xDF]);
    code.host(Call::Free);
    code.put(&[0x5B, 0xC3]);
    vec![(b"init".to_vec(), init), (b"release".to_vec(), drain), (b"drain".to_vec(), drain)]
}
