//! 暦の情報の列挙の引数の決め方と文字の変え方の、全ての値についての性質。表と Windows 実機との照合は
//! guest/calinfo.c の縦断試験。

use super::{Locale, Query, Region, Request, encoded, locale_of, reads_eras, request_of, western_byte};
use crate::codepage::CodePage;
use sake_winapi::error::WinError;

/// 誤りの順 (種類 → 呼び戻し・地域 → 暦) と、暦・コードページの選び方。
#[kani::proof]
#[kani::unwind(4)]
fn calendar_request_rules() {
    let proc: u32 = kani::any();
    let locale: u32 = kani::any();
    let calendar: u32 = kani::any();
    let kind: u32 = kani::any();
    let japanese: bool = kani::any();
    let acp = if japanese { CodePage::Japanese } else { CodePage::Western };
    let base = kind & 0x0FFF_FFFF;
    let valid_kind = (1..=0x37).contains(&base);
    let place = locale_of(locale, acp);
    match place {
        Locale::Known(Region::English) => assert!(locale == 0x409 || (!japanese && (locale == 0 || locale == 0x400 || locale == 0x800))),
        Locale::Known(Region::Japanese) => assert!(locale == 0x411 || (japanese && (locale == 0 || locale == 0x400 || locale == 0x800))),
        Locale::Invalid => assert!(locale & 0xFFF0_0000 != 0),
        Locale::Unmeasured => assert!(locale & 0xFFF0_0000 == 0 && locale != 0x409 && locale != 0x411 && locale != 0 && locale != 0x400 && locale != 0x800),
    }
    match request_of(proc, locale, calendar, kind, acp) {
        Request::Refused(error) if error == WinError::INVALID_FLAGS => {
            assert!(kind & 0x1000_0000 == 0 && !valid_kind && proc != 0);
            assert!(matches!(place, Locale::Known(_)));
        }
        Request::Refused(error) => {
            assert!(error == WinError::INVALID_PARAMETER && valid_kind && kind & 0x1000_0000 == 0);
            let calendar_missing = match place {
                Locale::Known(Region::English) => calendar != 0xFFFF_FFFF && calendar != 1 && calendar != 2,
                Locale::Known(Region::Japanese) => calendar != 0xFFFF_FFFF && !(1..=3).contains(&calendar),
                Locale::Invalid | Locale::Unmeasured => false,
            };
            assert!(proc == 0 || place == Locale::Invalid || calendar_missing);
        }
        Request::Unmeasured(_) => assert!(kind & 0x1000_0000 != 0 || place == Locale::Unmeasured || (!valid_kind && (proc == 0 || !matches!(place, Locale::Known(_))))),
        Request::Enumerate(Query { region, calendars, kind: index, code_page }) => {
            assert!(proc != 0 && valid_kind && kind & 0x1000_0000 == 0);
            assert_eq!(Locale::Known(region), place);
            assert_eq!(usize::try_from(base).ok(), Some(index));
            if calendar == 0xFFFF_FFFF {
                assert_eq!(calendars.len(), super::calendars(region).len());
            } else {
                assert!(calendars.len() == 1 && calendars.first() == Some(&calendar));
            }
            let wanted = if kind & 0x6000_0000 != 0 { acp } else { super::code_page(region) };
            assert!(code_page == wanted);
            let japanese_calendar = region == Region::Japanese && (calendar == 3 || calendar == 0xFFFF_FFFF);
            assert_eq!(reads_eras(&Query { region, calendars, kind: index, code_page }), japanese_calendar && (index == 3 || index == 4));
        }
    }
}

/// 1252 は ASCII をそのまま、CJK 統合漢字を `?` にし、他の文字を断る。どの文字列も 0 で終わる。
#[kani::proof]
#[kani::unwind(3)]
fn calendar_text_encoding() {
    let c: char = kani::any();
    match western_byte(c) {
        Some(byte) if c.is_ascii() => assert_eq!(u32::from(byte), u32::from(c)),
        Some(byte) => assert!(byte == b'?' && ('\u{4E00}'..='\u{9FFF}').contains(&c)),
        None => assert!(!c.is_ascii() && !('\u{4E00}'..='\u{9FFF}').contains(&c)),
    }
}

/// 1252 の ASCII 一文字の文字列はそのバイトと 0。
#[kani::proof]
#[kani::unwind(3)]
fn calendar_text_ascii() {
    let ascii: u8 = kani::any();
    kani::assume(ascii.is_ascii() && ascii != 0);
    let mut buffer = [0u8; 4];
    let text = char::from(ascii).encode_utf8(&mut buffer);
    let Some(out) = encoded(text, CodePage::Western) else { panic!("ASCII の文字は 1252 で表せる") };
    assert_eq!(out.len(), 2);
    assert_eq!(out[0], ascii);
    assert_eq!(out[1], 0);
}
