//! 実行ファイルの W クラスの記述子と、A の操作へ渡す前の境界。

#[kani::proof]
#[kani::unwind(1)]
fn user_ordinary_wide_class_layout() {
    let fields: [u32; 12] = kani::any();
    let [size, style, proc_addr, class_extra, window_extra, owner, icon, cursor, brush, menu, name, small_icon] = fields;
    let exe: u32 = kani::any();
    let image: Option<u32> = kani::any();
    let other = style | class_extra | window_extra | icon | cursor | brush | menu | small_icon;
    let result = wide_input(fields, exe, image);
    let plain = other == 0 && name > 65535 && owner != 0 && owner == exe && proc_addr != 0 && image == Some(exe);
    assert_eq!(result.is_some(), plain && (size == 44 || size == 48));
    if let Some(input) = result {
        assert_eq!(input.short, size == 44);
        assert_eq!(input.instance, owner);
        assert_eq!(input.proc_addr, proc_addr);
        assert_eq!(input.name, name);
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_ansi_class_gate() {
    let wide: bool = kani::any();
    let encoding = if wide { ClassEncoding::Wide } else { ClassEncoding::Ansi };
    assert_eq!(require_ansi("GetClassInfoA", encoding).is_err(), wide);
    assert_eq!(require_ansi("CreateWindowExA", encoding).is_err(), wide);
    assert_eq!(require_ansi("UnregisterClassA", encoding).is_err(), wide);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_wide_class_descriptor_words() {
    let [style, proc_addr, window_extra, instance, icon, cursor, background, name]: [u32; 8] = kani::any();
    let class = super::Class {
        encoding: ClassEncoding::Wide, key: Vec::new(), name: Vec::new(), atom: 0xc000, instance, proc_addr, style, window_extra,
        icons: super::icon::ClassIcons::registered(icon, 0), background, cursor, menu_name: None, windows: Usage::default(),
    };
    let [size, s, p, class_extra, extra, owner, i, c, brush, menu, asked, small] = super::wide_info(&class, name);
    assert_eq!((size, class_extra, menu, small), (48, 0, 0, 0));
    assert_eq!((s, p, extra, owner, i, c, brush, asked), (style, proc_addr, window_extra, instance, icon, cursor, background, name));
}

/// WNDCLASSEXA は cbSize 48 のときだけ、cbSize と hIconSm を除いた欄を WNDCLASSA の順に並べ、hIconSm を分ける。
#[kani::proof]
#[kani::unwind(1)]
fn user_ansi_class_ex_words() {
    let fields: [u32; 12] = kani::any();
    let [size, style, proc_addr, class_extra, window_extra, instance, icon, cursor, background, menu, name, small] = fields;
    match super::ansi_fields_of_ex(fields) {
        Some((ansi, got_small)) => {
            assert!(size == 48);
            let [a0, a1, a2, a3, a4, a5, a6, a7, a8, a9] = ansi;
            assert!(a0 == style && a1 == proc_addr && a2 == class_extra && a3 == window_extra && a4 == instance);
            assert!(a5 == icon && a6 == cursor && a7 == background && a8 == menu && a9 == name);
            assert!(got_small == small);
        }
        None => assert_ne!(size, 48),
    }
}

/// クラスの登録のアイコン: 0 の小さいアイコンは渡されなかったもの、他は渡されたハンドルのまま。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_icons_registered() {
    use crate::win::user32::class::icon::{ClassIcons, Small};
    let (big, small): (u32, u32) = (kani::any(), kani::any());
    let icons = ClassIcons::registered(big, small);
    assert!(icons.big == big && !icons.replaced);
    assert_eq!(icons.small, if small == 0 { Small::Missing } else { Small::Given(small) });
}

use super::{ClassEncoding, require_ansi, wide_input};
use crate::win::user32::usage::Usage;
