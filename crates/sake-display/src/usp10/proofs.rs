//! usp10 の表の置き場所と、数字の置き換えの規則の証明。Windows 実機との照合は guest/dxfont.c の縦断試験。

use super::script::{SCRIPT_COUNT, SCRIPTS, digit_substitution, layout, Layout};
use sake::guest::GRANULE;
use sake::run::CodePage;

/// ポインタの並び・SCRIPT_PROPERTIES の並び・SCRIPT_CACHE の区画は重ならず、区画は 16 の倍数から領域の中で始まる。
#[kani::proof]
#[kani::unwind(1)]
fn usp10_layout_fits() {
    let Layout { wide, records, cells } = layout();
    let count = SCRIPT_COUNT;
    assert_eq!(count as usize, SCRIPTS.len());
    assert!(wide >= count * 4 && wide % 8 == 0);
    assert_eq!(records, wide + count * 8);
    assert!(cells >= records + count * 8 && cells < records + count * 8 + 16);
    assert_eq!(cells % 16, 0);
    assert!(cells + 16 <= GRANULE);
}

/// 国の数字の言語はいつも英語で、置き換えはしない。使う人のロケールは、機械のコードページの言語と同じ答え。
#[kani::proof]
#[kani::unwind(1)]
fn usp10_digit_substitution() {
    let locale: u32 = kani::any();
    let code_page = if kani::any() { CodePage::Japanese } else { CodePage::Western };
    match digit_substitution(locale, code_page) {
        Some([languages, substitute]) => {
            assert_eq!(languages & 0xFFFF, 9);
            assert_eq!(substitute, 1);
            assert!(locale == 0x400 || languages >> 16 == locale & 0x3FF);
        }
        None => assert!(locale != 0x400 && locale != 0x409 && locale != 0x411),
    }
    let own = if code_page == CodePage::Japanese { 0x411 } else { 0x409 };
    let (Some([user, first]), Some([named, second])) = (digit_substitution(0x400, code_page), digit_substitution(own, code_page)) else { unreachable!() };
    assert_eq!((user, first), (named, second));
}
