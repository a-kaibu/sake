//! DXBC の入れ物の Kani の証明。

use super::{packed, words_of};

/// 番地 `at` の小さい桁からの語。
fn word(container: &[u8], at: usize) -> u32 {
    let bytes = [container[at], container[at + 1], container[at + 2], container[at + 3]];
    u32::from_le_bytes(bytes)
}

/// 二つの部分の入れ物は、前書きの大きさ・版・数の欄と部分の番地が実際の並びに合い、部分の名前と中身がその番地にあり、隙間が無い。
#[kani::proof]
#[kani::unwind(17)]
fn dxbc_parts_stand_where_the_header_says() {
    let (first, second): ([u8; 4], [u8; 4]) = kani::any();
    let (one, two): ([u8; 4], [u8; 3]) = kani::any();
    let container = packed(&[(first, &one), (second, &two)]).unwrap();
    assert!(container.len() == 32 + 8 + 12 + 11 && container[..4] == *b"DXBC");
    assert!(word(&container, 20) == 1 && word(&container, 24) == 63 && word(&container, 28) == 2);
    assert!(word(&container, 32) == 40 && word(&container, 36) == 52);
    assert!(container[40..44] == first && word(&container, 44) == 4 && container[48..52] == one);
    assert!(container[52..56] == second && word(&container, 56) == 3 && container[60..63] == two);
}

/// 塊の語を小さい桁からのバイトに戻すと、元のバイトの後に 0 が続く。
#[kani::proof]
#[kani::unwind(17)]
fn dxbc_words_keep_the_bytes() {
    let bytes: [u8; 7] = kani::any();
    let words = words_of(&bytes);
    let [a, b, c, d] = words[0].to_le_bytes();
    let [e, f, g, h] = words[1].to_le_bytes();
    assert!([a, b, c, d, e, f, g] == bytes && h == 0);
    for word in &words[2..] {
        assert!(*word == 0);
    }
}
