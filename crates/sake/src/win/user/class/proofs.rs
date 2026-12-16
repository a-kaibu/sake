//! 実行ファイルの W クラスの記述子と、A の操作へ渡す前の境界。

use super::{ClassEncoding, require_ansi, wide_input};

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
