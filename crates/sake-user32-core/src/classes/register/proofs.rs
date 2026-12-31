//! WNDCLASSEX の欄の並べ替え。

use sake_kernel32_core::encoding::Encoding;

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
