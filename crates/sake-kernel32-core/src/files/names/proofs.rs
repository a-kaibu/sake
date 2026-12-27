//! 名前のコードページの選び方の証明。

use super::{Letters, NameKind, NamePage};
use crate::codepage::CodePage;

/// どちらの種類でも返す名前は ANSI のままで、932 の地域は読み方も変わらず、西欧の地域の OEM だけを 437 で読む。
#[kani::proof]
#[kani::unwind(1)]
fn file_names_stay_ansi() {
    assert_eq!(NameKind::default().answer(), 1);
    assert_eq!(NameKind::Oem.answer(), 0);
    let region = if kani::any() { CodePage::Japanese } else { CodePage::Western };
    let kind = if kani::any() { NameKind::Ansi } else { NameKind::Oem };
    let page = NamePage { region, kind };
    assert_eq!(page.answers(), region);
    assert_eq!(page == NamePage::ansi(region), kind == NameKind::Ansi);
    let expected = match (region.number(), kind.answer()) {
        (932, _) => Letters::Japanese,
        (_, 1) => Letters::Western,
        (_, _) => Letters::Oem437,
    };
    assert_eq!(page.letters(), expected);
}
