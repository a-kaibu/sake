//! WNDCLASSEXW の欄の並べ替え。

use sake_kernel32_core::encoding::Encoding;
use sake_winapi::args::Hinstance;

use super::wide_info;
use crate::classes::{Class, ClassIcons, Registration, Usage};

/// 範囲: i386 の WNDCLASSEXW の 12 語と、クラスに記録した全 32 ビット値・照会した名前からの対応。所有者の解決、文字種の境界、ゲストへの書き込みとは別。
#[kani::proof]
#[kani::unwind(1)]
fn user_wide_class_descriptor_words() {
    let [style, proc_addr, window_extra, instance, icon, cursor, background, name]: [u32; 8] = kani::any();
    let bytes: u32 = kani::any();
    let class = Class {
        encoding: Encoding::Wide, key: Box::default(), name: Vec::new(), atom: 0xc000, instance, proc_addr, style, window_extra,
        icons: ClassIcons::registered(Registration { big: icon, small: 0 }), background, cursor, menu_name: None, windows: Usage::default(),
    };
    let [size, s, p, class_extra, extra, owner, i, c, brush, menu, asked, small] = wide_info(&class, Hinstance(instance), bytes, sake_winapi::guest::Va::new(name));
    assert_eq!((size, class_extra, menu, small), (48, bytes, 0, 0));
    assert_eq!((s, p, extra, owner, i, c, brush, asked), (style, proc_addr, window_extra, instance, icon, cursor, background, name));
}
