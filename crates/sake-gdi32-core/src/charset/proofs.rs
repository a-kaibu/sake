//! 文字セットの組の証明。

use super::{CHARSETS, Key, Place, Set, oem_bits, place, set_of};
use sake_kernel32_core::codepage::CodePage;

/// 三つの鍵のどれで引いても同じ組になり、表に無い鍵では引けない。
#[kani::proof]
#[kani::unwind(19)]
fn gdi_charset_keys() {
    let at: usize = kani::any();
    kani::assume(at < CHARSETS.len());
    let (charset, page, bits) = CHARSETS[at];
    let set = Some(Set { charset, page, bits: [bits, 0] });
    assert_eq!(set_of(Key::Charset(charset)), set);
    assert_eq!(set_of(Key::Page(page)), set);
    assert_eq!(set_of(Key::Bits(bits)), set);
    let key: u32 = kani::any();
    if let Some(found) = set_of(Key::Bits(key)) {
        assert_eq!(found.bits, [key, 0]);
        assert!(key.is_power_of_two());
    }
}

/// ロケールの組の二つ目の語: 任意の一つ目の語。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_charset_oem() {
    let bits: u32 = kani::any();
    assert_eq!(oem_bits(bits), if bits > 0xFFFF { bits } else { 0x30_0030 });
}

/// 測った範囲の外の番号と、日本語の機械での言語 0 の番号は、表を引かずに決まる。
#[kani::proof]
#[kani::unwind(12)]
fn gdi_charset_place() {
    let locale: u32 = kani::any();
    let outside = locale >> 16 > 1 || locale & 0x8000 != 0 || locale & 0x3FF >= 0xA0;
    if outside {
        assert_eq!(place(locale, CodePage::Western), Place::Unmeasured);
        assert_eq!(place(locale, CodePage::Japanese), Place::Unmeasured);
    } else if locale & 0x3FF == 0 {
        let machine = locale == 0 || locale == 0x400 || locale == 0x800;
        assert_eq!(place(locale, CodePage::Japanese), if machine { Place::Page(932) } else { Place::Unmeasured });
    }
}
