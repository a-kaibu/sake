use super::{AMPERSAND, MenuFont};
use crate::end::{End, Unsupported};
use crate::run::CodePage;
use crate::win::cases::{Case, User32Case};

/// 幅を測っていない文字の停止か。
fn is_unmeasured(result: &Result<i32, End>) -> bool {
    matches!(result, Err(End::Unsupported(Unsupported::Api { case: Case::User32(User32Case::UnmeasuredCharWidth), .. })))
}

/// 幅はどちらの書体でも Windows 実機で測った表の文字だけから足し、表に無い文字のある名前は測っていない幅で並べずに拒む。
#[test]
fn a_name_with_an_unmeasured_char_is_refused() {
    for pages in [CodePage::Japanese, CodePage::Western] {
        let font = MenuFont::of(pages);
        let mut name: Vec<u16> = font.chars.iter().take(3).map(|&(code, _)| code).collect();
        let sum: i32 = font.chars.iter().take(3).map(|&(_, advance)| i32::from(advance)).sum();
        assert_eq!(font.text_width(&name), Ok(sum), "{pages:?}");
        let unmeasured = (0..=u16::MAX).find(|unit| *unit != AMPERSAND && font.advance(*unit).is_err());
        name.extend(unmeasured);
        assert!(is_unmeasured(&font.text_width(&name)), "{pages:?} {:?}", font.text_width(&name));
    }
}

/// 下線の印の扱いを測っていない 1252 の書体は `&` を拒み、932 の書体は印を幅 0 で数える。
#[test]
fn an_ampersand_needs_a_measured_mark_rule() {
    let name: Vec<u16> = "A&B".encode_utf16().collect();
    let plain: Vec<u16> = "AB".encode_utf16().collect();
    assert!(is_unmeasured(&MenuFont::of(CodePage::Western).text_width(&name)));
    let japanese = MenuFont::of(CodePage::Japanese);
    assert_eq!(japanese.text_width(&name), japanese.text_width(&plain));
}

/// 幅の表は文字の順で重なりが無い (二分探索の前提)。
#[test]
fn the_tables_are_sorted() {
    for pages in [CodePage::Japanese, CodePage::Western] {
        assert!(MenuFont::of(pages).chars.is_sorted_by(|(left, _), (right, _)| left < right), "{pages:?}");
    }
}
