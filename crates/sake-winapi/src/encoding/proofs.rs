//! 文字種ごとに選ぶ値。

use super::Encoding;

/// 関数の名前は文字種の側、終わりの 0 は一単位の長さ、IsWindowUnicode は W 版だけ 1。終わりの単位は、読むバイトの全てが 0 のもの。
#[kani::proof]
#[kani::unwind(3)]
fn user_encoding_words() {
    let wide: bool = kani::any();
    let encoding = if wide { Encoding::Wide } else { Encoding::Ansi };
    // 長さの違う名前なら、比べる代わりに長さでどちらかが決まる。
    assert_eq!(encoding.pick("A", "WW").len(), if wide { 2 } else { 1 });
    assert_eq!(encoding.terminator().len(), if wide { 2 } else { 1 });
    assert!(encoding.terminator().iter().all(|&byte| byte == 0));
    assert_eq!(encoding.unicode(), u32::from(wide));
    let one: [u8; 2] = kani::any();
    let [low, high] = one;
    assert_eq!(encoding.ends(one), low == 0 && (encoding.unit_len() == 1 || high == 0));
}
