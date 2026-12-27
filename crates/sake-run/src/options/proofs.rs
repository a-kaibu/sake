//! 書体の一覧の選び方の証明。

use super::FontList;

/// 一覧に出すのは、測った一覧の全てを出すときか、ファイルに面が有るときだけであること。
#[kani::proof]
#[kani::unwind(1)]
fn font_list_shows() {
    let held: bool = kani::any();
    assert_eq!(FontList::Supplied.shows(held), held);
    assert!(FontList::Measured.shows(held));
}
