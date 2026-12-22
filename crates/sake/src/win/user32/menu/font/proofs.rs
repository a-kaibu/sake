//! メニューの書体の下線の印 (`drawn`) と合字 (`joins`) の性質。

/// メニューの名前の `&` の続き (四つまで) は二つごとに一つ描き、続きの終わりが下線の印になるのは奇数個のときだけ。他の文字は
/// いつも描き、印を消す。
#[kani::proof]
#[kani::unwind(6)]
fn user_menu_mark() {
    use crate::win::user32::menu::font::{AMPERSAND, drawn};
    let count: u8 = kani::any();
    kani::assume(count <= 4);
    let (mut mark, mut shown) = (false, 0u8);
    for _ in 0..count {
        let (next, draws) = drawn(mark, AMPERSAND);
        mark = next;
        shown += u8::from(draws);
    }
    assert!(shown == count / 2);
    assert!(mark == (count % 2 == 1));
    let unit: u16 = kani::any();
    kani::assume(unit != AMPERSAND);
    assert!(drawn(mark, unit) == (false, true));
}

/// メニューの書体の合字は ff・fi・fl だけ。任意の二文字。
#[kani::proof]
#[kani::unwind(1)]
fn user_menu_joins() {
    let before: u16 = kani::any();
    let unit: u16 = kani::any();
    let after_f = u32::from(before) == u32::from('f');
    let is = |char: char| u32::from(unit) == u32::from(char);
    assert_eq!(crate::win::user32::menu::font::joins(before, unit), after_f && (is('f') || is('i') || is('l')));
}
