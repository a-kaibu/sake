//! 地域の情報 (GetSystemDefaultLCID の既定の地域 `locale_of`・EnumSystemLocalesA・GetLocaleInfoA) の Kani ハーネス。
//! Windows 実機との照合は guest/lcdump.c・guest/locales.c の縦断試験。

use super::locale_of;
use crate::run::CodePage;

/// 範囲: locale_of の両方のコードページの設定。
#[kani::proof]
#[kani::unwind(1)]
fn default_locale_of_code_page() {
    assert_eq!(locale_of(CodePage::Japanese), 0x0411);
    assert_eq!(locale_of(CodePage::Western), 0x0409);
}

/// EnumSystemLocalesA は 0・LCID_INSTALLED・LCID_SUPPORTED で表の地域、LCID_ALTERNATE_SORTS で並べ方の違う地域を渡し、
/// 3 と 8 を断り、他の全ての旗は測っていない。
#[kani::proof]
#[kani::unwind(6)]
fn locale_listing_flags() {
    use super::{Listing, listing};
    let flags: u32 = kani::any();
    let expected = match flags {
        0..=2 => Listing::Installed,
        4 => Listing::AlternateSorts,
        3 | 8 => Listing::Refused,
        _ => Listing::Unmeasured,
    };
    assert_eq!(listing(flags), expected);
}

/// 表の地域の LOCALE_ILANGUAGE は番号の下の 16 ビットの 4 桁の小文字の 16 進。任意の番号で、各桁はその 4 ビットの
/// 0-9a-f。
#[kani::proof]
#[kani::unwind(6)]
fn installed_region_values() {
    let lcid: u32 = kani::any();
    let digits = super::hex4(lcid);
    let [low, high, _, _] = lcid.to_le_bytes();
    let nibbles = [high >> 4, high & 0xF, low >> 4, low & 0xF];
    for (digit, nibble) in digits.iter().zip(nibbles) {
        let expected = if nibble < 10 { b'0' + nibble } else { b'a' + (nibble - 10) };
        assert_eq!(*digit, expected);
    }
}

/// 画面の言語の表の任意の種類と任意の地域で、日本語の設定の値は画面の言語の表から引き、0 で終わる。
/// 表に無い種類が英語の画面の表と同じになることは、試験 japanese_screen_names_come_first が測った全ての種類で確かめる
/// (記号の種類で 160 余りの表を引くと 300 秒に収まらない)。
#[kani::proof]
#[kani::unwind(20)]
fn kernel32_japanese_screen_names() {
    let index: usize = kani::any();
    kani::assume(index < super::JAPANESE_SCREEN.len());
    let Some(&(kind, _, _)) = super::JAPANESE_SCREEN.get(index) else { return };
    super::japanese_screen_holds(kind, kani::any());
}
