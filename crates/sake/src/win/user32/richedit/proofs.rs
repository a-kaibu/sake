//! RichEdit のクラスの WNDCLASSEXA の語 (`class_info_words`) の性質。Windows 実機との照合は guest/richedit.c の縦断試験。

use super::{CLASS_BACKGROUND, CLASS_STYLE, class_info_words};

/// 様式・手続き・追加のバイト・背景・名前はそれぞれの欄 (0・1・3・7・9 番目の語) に入り、モジュール・アイコン・カーソル・
/// メニュー・クラスの追加のバイト・小さなアイコンは 0。
#[kani::proof]
#[kani::unwind(7)]
fn rich_class_info_words() {
    let proc_addr: u32 = kani::any();
    let window_extra: u32 = kani::any();
    let name: u32 = kani::any();
    let words = class_info_words(proc_addr, window_extra, name);
    assert_eq!(words[0], CLASS_STYLE);
    assert_eq!(words[1], proc_addr);
    assert_eq!(words[3], window_extra);
    assert_eq!(words[7], CLASS_BACKGROUND);
    assert_eq!(words[9], name);
    for index in [2usize, 4, 5, 6, 8, 10] {
        assert_eq!(words[index], 0);
    }
}
