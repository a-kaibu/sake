//! `RichEdit` のクラスの WNDCLASSEXA の語の性質。Windows 実機との照合は guest/richedit.c の縦断試験。

use sake_winapi::guest::Va;

use super::{Made, RICH_CLASS_BACKGROUND, RICH_CLASS_STYLE, rich_info};

/// 様式・手続き・追加のバイト・背景・名前はそれぞれの欄に入り、cbSize の他の欄は 0。
#[kani::proof]
#[kani::unwind(1)]
fn rich_class_info_words() {
    let [proc_addr, window_extra, name]: [u32; 3] = kani::any();
    let words = rich_info(Made { atom: kani::any(), proc_addr, window_extra }, Va::new(name));
    let [size, style, p, class_extra, extra, owner, icon, cursor, brush, menu, asked, small] = words;
    assert_eq!((size, style, p, extra, brush, asked), (48, RICH_CLASS_STYLE, proc_addr, window_extra, RICH_CLASS_BACKGROUND, name));
    assert_eq!((class_extra, owner, icon, cursor, menu, small), (0, 0, 0, 0, 0, 0));
}
