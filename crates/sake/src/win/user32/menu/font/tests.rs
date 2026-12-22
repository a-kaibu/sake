use super::MenuFont;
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
        let unmeasured = (0..=u16::MAX).find(|unit| font.advance(*unit).is_err());
        name.extend(unmeasured);
        assert!(is_unmeasured(&font.text_width(&name)), "{pages:?} {:?}", font.text_width(&name));
    }
}

/// `text` の幅。
fn width(pages: CodePage, text: &str) -> Result<i32, End> {
    let units: Vec<u16> = text.encode_utf16().collect();
    MenuFont::of(pages).text_width(&units)
}

/// 字詰めは描く文字の組で決まり、間の下線の印は組を分けず、`&&` の描く `&` は組を分ける。
#[test]
fn a_mark_does_not_separate_a_pair() {
    for pages in [CodePage::Japanese, CodePage::Western] {
        let (upper, lower) = (width(pages, "T"), width(pages, "e"));
        let closer = |text: &str| Some(upper.as_ref().ok()? + lower.as_ref().ok()? - width(pages, text).ok()?);
        assert_eq!((closer("Te"), closer("T&e"), closer("&Te")), (Some(1), Some(1), Some(1)), "{pages:?}");
        assert_eq!(closer("T&&e").map(|closer| closer + width(pages, "&&").unwrap_or(0)), Some(0), "{pages:?}");
    }
}

/// 幅と字詰めの表は文字の順で重なりが無い (二分探索の前提)。
#[test]
fn the_tables_are_sorted() {
    for pages in [CodePage::Japanese, CodePage::Western] {
        assert!(MenuFont::of(pages).chars.is_sorted_by(|(left, _), (right, _)| left < right), "{pages:?}");
        assert!(MenuFont::of(pages).pairs.is_sorted_by(|(left, _), (right, _)| left < right), "{pages:?}");
    }
}
