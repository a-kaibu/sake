//! 題名を写す数と、文字を運ぶメッセージの証明。

use sake_kernel32_core::encoding::Encoding;

/// 題名を写す単位の数: 大きさ 0 は写さず、A 版の負は 0、他は入れ物の終わりの 0 の分を除いて収まるだけ。任意の文字種・長さ・大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_title_count() {
    let (wide, len, size): (bool, u32, u32) = kani::any();
    let encoding = if wide { Encoding::Wide } else { Encoding::Ansi };
    match super::title_count(encoding, super::Room { len, size }) {
        None => assert!(size == 0),
        Some(count) if !wide && size > i32::MAX.cast_unsigned() => assert!(count == 0),
        Some(count) => assert!(count <= len && count < size && (count == len || count == size - 1)),
    }
}

/// 文字を運ぶメッセージ: 題名・作成・名前の知らせ・文字の入力・コントロールの範囲だけ。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_text_messages() {
    let message: u32 = kani::any();
    let got = super::carries_text(message);
    if message >= 0x0400 {
        assert!(!got);
    }
    let single = [0x01, 0x0C, 0x0D, 0x0E, 0x1A, 0x1B, 0x81, 0x0102, 0x0103, 0x0106, 0x0107, 0x0286];
    let [a, b, c, d, e, f, g, h, i, j, k, l] = single;
    let listed = message == a || message == b || message == c || message == d || message == e || message == f || message == g || message == h || message == i || message == j || message == k || message == l;
    let ranged = (0xB0..0xE0).contains(&message) || (0x0140..0x0170).contains(&message) || (0x0180..0x01C0).contains(&message);
    assert!(got == (listed || ranged));
}
