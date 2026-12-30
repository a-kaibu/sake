//! WNDCLASSEX の欄の並べ替えと、文字種の違うクラスの境界。

use super::{Encoding, require_encoding};
use sake_user32_core::classes::{ClassIcons, Registration, Usage};

/// 関数と同じ文字種のクラスだけを通す。
#[kani::proof]
#[kani::unwind(1)]
fn user_ansi_class_gate() {
    let pick = |wide: bool| if wide { Encoding::Wide } else { Encoding::Ansi };
    let (api, class): (bool, bool) = kani::any();
    assert_eq!(require_encoding("CreateWindowEx", pick(api), pick(class)).is_ok(), api == class);
}

/// 範囲: i386 の WNDCLASSEXW の 12 語と、クラスに記録した全 32 ビット値・照会した名前からの対応。所有者の解決、文字種の境界、ゲストへの書き込みとは別。
#[kani::proof]
#[kani::unwind(1)]
fn user_wide_class_descriptor_words() {
    let [style, proc_addr, window_extra, instance, icon, cursor, background, name]: [u32; 8] = kani::any();
    let bytes: u32 = kani::any();
    let class = sake_user32_core::classes::Class {
        encoding: Encoding::Wide, key: Box::default(), name: Vec::new(), atom: 0xc000, instance, proc_addr, style, window_extra,
        icons: ClassIcons::registered(Registration { big: icon, small: 0 }), background, cursor, menu_name: None, windows: Usage::default(),
    };
    let [size, s, p, class_extra, extra, owner, i, c, brush, menu, asked, small] = super::query::wide_info(&class, sake::win::args::Hinstance(instance), bytes, name);
    assert_eq!((size, class_extra, menu, small), (48, bytes, 0, 0));
    assert_eq!((s, p, extra, owner, i, c, brush, asked), (style, proc_addr, window_extra, instance, icon, cursor, background, name));
}

/// 48 バイトの記述子の答えは、cbSize と hIconSm を除いた欄を WNDCLASSA の順に並べたものと hIconSm。
fn assert_split(got: ([u32; 10], u32), fields: [u32; 12]) {
    let [size, style, proc_addr, class_extra, window_extra, instance, icon, cursor, background, menu, name, small] = fields;
    let ([a0, a1, a2, a3, a4, a5, a6, a7, a8, a9], got_small) = got;
    assert!(size == 48 && got_small == small);
    assert!(a0 == style && a1 == proc_addr && a2 == class_extra && a3 == window_extra && a4 == instance);
    assert!(a5 == icon && a6 == cursor && a7 == background && a8 == menu && a9 == name);
}

/// A 版は cbSize 48 だけを受け、他の大きさは無効な引数。
#[kani::proof]
#[kani::unwind(1)]
fn user_ansi_class_ex_words() {
    let fields: [u32; 12] = kani::any();
    let [size, ..] = fields;
    match super::class_ex_fields(Encoding::Ansi, fields) {
        Ok(Some(got)) => assert_split(got, fields),
        Ok(None) => assert_ne!(size, 48),
        Err(_) => unreachable!(),
    }
}

/// W 版の 44 は無効な引数、W 版の他の大きさと NULL のモジュールは止める。
#[kani::proof]
#[kani::unwind(1)]
fn user_ordinary_wide_class_layout() {
    let fields: [u32; 12] = kani::any();
    let [size, _, _, _, _, instance, ..] = fields;
    match super::class_ex_fields(Encoding::Wide, fields) {
        Ok(Some(got)) => {
            assert_ne!(instance, 0);
            assert_split(got, fields);
        }
        Ok(None) => assert_eq!(size, 44),
        Err(_) => assert!(size != 44 && (size != 48 || instance == 0)),
    }
}

/// クラスの登録のアイコン: 0 の小さいアイコンは渡されなかったもの、他は渡されたハンドルのまま。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_icons_registered() {
    use sake_user32_core::classes::Small;
    let (big, small): (u32, u32) = (kani::any(), kani::any());
    let icons = ClassIcons::registered(Registration { big, small });
    assert!(icons.big == big && !icons.replaced);
    assert_eq!(icons.small, if small == 0 { Small::Missing } else { Small::Given(small) });
}
