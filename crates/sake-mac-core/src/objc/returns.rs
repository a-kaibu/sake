//! 戻り値の手渡し: 呼び出し元が戻り値をすぐ受け取る形なら、`objc_autoreleaseReturnValue` は自動解放せずに渡す。
//!
//! x86-64 の形は objc4 の `callerAcceptsOptimizedReturn`: 戻り先が `mov rdi, rax` で、続けて受け取る関数を呼ぶ。手渡すか
//! どうかで `dealloc` の時が変わるので、同じ形を見る。

/// 戻り先の命令が呼ぶもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiving {
    /// この番地の命令を呼ぶ (実行ファイルの跳び板)。
    Call(u64),
    /// この番地の欄の指す先を呼ぶ。
    Through(u64),
}

/// `after` から `distance` (符号付き 32 ビット) 進んだ番地。
fn relative(after: u64, distance: [u8; 4]) -> u64 {
    after.wrapping_add_signed(i64::from(i32::from_le_bytes(distance)))
}

/// 戻り先 `back` の命令 `code` が戻り値を受けて呼ぶ先。受け取る形でなければ `None`。
///
/// # 契約
/// - 後: `mov rdi, rax` の後の `call rel32` か `call [rip+x]` の先 @test(sake-mac-core objc::returns::tests::the_receiving_calls_are_read)
///
/// 篩型で絞らない: どのバイトの並びでも
#[must_use]
pub fn receiving(code: &[u8], back: u64) -> Option<Receiving> {
    match *code {
        [0x48, 0x89, 0xC7, 0xE8, a, b, c, d, ..] => Some(Receiving::Call(relative(back.wrapping_add(8), [a, b, c, d]))),
        [0x48, 0x89, 0xC7, 0xFF, 0x15, a, b, c, d, ..] => Some(Receiving::Through(relative(back.wrapping_add(9), [a, b, c, d]))),
        _ => None,
    }
}

/// `at` の跳び板 (`jmp [rip+x]`) が跳ぶ先を持つ欄の番地。跳び板でなければ `None`。
///
/// # 契約
/// - 後: `jmp [rip+x]` の欄の番地 @test(sake-mac-core objc::returns::tests::the_receiving_calls_are_read)
///
/// 篩型で絞らない: どのバイトの並びでも
#[must_use]
pub fn jump(code: &[u8], at: u64) -> Option<u64> {
    match *code {
        [0xFF, 0x25, a, b, c, d, ..] => Some(relative(at.wrapping_add(6), [a, b, c, d])),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
