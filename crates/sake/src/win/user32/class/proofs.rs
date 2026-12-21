//! WNDCLASSEX の欄の並べ替えと、文字種の違うクラスの境界。

use super::{Encoding, require_encoding};

/// 関数と同じ文字種のクラスだけを通す。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_encoding_gate() {
    let pick = |wide: bool| if wide { Encoding::Wide } else { Encoding::Ansi };
    let (api, class): (bool, bool) = kani::any();
    assert_eq!(require_encoding("CreateWindowEx", pick(api), pick(class)).is_ok(), api == class);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_wide_class_descriptor_words() {
    let [style, proc_addr, window_extra, instance, icon, cursor, background, name]: [u32; 8] = kani::any();
    let class = super::Class {
        encoding: Encoding::Wide, key: Vec::new(), name: Vec::new(), atom: 0xc000, instance, proc_addr, style, window_extra,
        icon, icon_small: 0, icon_replaced: false, background, cursor, menu_name: None, windows: 0,
    };
    let [size, s, p, class_extra, extra, owner, i, c, brush, menu, asked, small] = super::wide_info(&class, name);
    assert_eq!((size, class_extra, menu, small), (48, 0, 0, 0));
    assert_eq!((s, p, extra, owner, i, c, brush, asked), (style, proc_addr, window_extra, instance, icon, cursor, background, name));
}

/// cbSize 48 のときだけ、cbSize と hIconSm を除いた欄を WNDCLASSA の順に並べ、hIconSm を分ける。A 版の他の大きさと
/// W 版の 44 は無効な引数、W 版の他の大きさと NULL のモジュールは止める。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_ex_words() {
    let fields: [u32; 12] = kani::any();
    let wide: bool = kani::any();
    let [size, style, proc_addr, class_extra, window_extra, instance, icon, cursor, background, menu, name, small] = fields;
    match super::class_ex_fields(if wide { Encoding::Wide } else { Encoding::Ansi }, fields) {
        Ok(Some((words, got_small))) => {
            assert!(size == 48 && (!wide || instance != 0));
            let [a0, a1, a2, a3, a4, a5, a6, a7, a8, a9] = words;
            assert!(a0 == style && a1 == proc_addr && a2 == class_extra && a3 == window_extra && a4 == instance);
            assert!(a5 == icon && a6 == cursor && a7 == background && a8 == menu && a9 == name);
            assert!(got_small == small);
        }
        Ok(None) => assert!(if wide { size == 44 } else { size != 48 }),
        Err(_) => assert!(wide && size != 44 && (size != 48 || instance == 0)),
    }
}
