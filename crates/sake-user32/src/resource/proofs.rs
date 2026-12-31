//! 共有の小さいアイコンの形。

/// 共有の小さいアイコンの形: 四つの語のどれか一つでも違えば偽。
#[kani::proof]
#[kani::unwind(1)]
fn user_shared_small_icon() {
    let [kind, width, height, flags]: [u32; 4] = kani::any();
    let got = super::is_shared_small_icon(kind, [width, height], flags);
    assert!(got == (kind == 1 && width == 16 && height == 16 && flags == 0x8000));
}
