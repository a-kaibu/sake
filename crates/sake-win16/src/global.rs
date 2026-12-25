//! 大域ヒープの塊の大きさと、ハンドルとセレクターの対応。
//!
//! 動かせる塊のハンドルは頭のセレクターの最下位を落とした値、固定の塊のハンドルはセレクターそのもの。

use core::num::NonZeroU32;

#[cfg(test)]
mod tests;

/// 塊の大きさの単位。
const UNIT: u32 = 16;

/// `size` バイトを頼んだ塊の大きさ。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 0 は 16、他は 16 の倍数へ切り上げた大きさ @test(a_size_is_rounded_up_to_the_unit)
///
/// 篩型で絞らない: 大きさはどの値でも (溢れは断る)
#[must_use]
pub fn block_size(size: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(size.max(1).checked_next_multiple_of(UNIT)?)
}

/// ハンドルかセレクター `value` の塊の、頭のセレクター。
///
/// # 契約
/// - 後: 下位の語の最下位を立てた値 (上位の語は見ない) @test(a_handle_names_the_head_of_its_block)
///
/// 篩型で絞らない: 値はプログラムが渡したまま (塊かは使う側が表で確かめる)
#[must_use]
pub const fn head(value: u32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high]) | 1
}

/// 頭のセレクターが `selector` の塊のハンドル。
///
/// # 契約
/// - 後: 動かせる塊は最下位を落とした値、固定の塊はセレクターそのもの。どちらも [`head`] で元のセレクターに戻る @test(a_handle_names_the_head_of_its_block)
///
/// 篩型で絞らない: 値はどれでも (写すだけ)
#[must_use]
pub const fn handle(selector: u16, movable: bool) -> u16 {
    if movable { selector & !1 } else { selector }
}
