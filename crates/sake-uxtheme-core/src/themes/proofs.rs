//! テーマの有無を問う関数の Kani の証明。

use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::{Themes, get_theme_app_properties, is_app_themed, is_theme_active};

/// IsAppThemed は前に呼んでいなければ FALSE、呼んでいれば TRUE。IsThemeActive は TRUE、GetThemeAppProperties は 3 で、前に
/// IsAppThemed を呼んだかに依らない。どれも最後のエラーを 0 にする。
#[kani::proof]
#[kani::unwind(1)]
fn uxtheme_app_themed_answer() {
    let mut themes = Themes::default();
    let asked: bool = kani::any();
    themes.app_asked = asked;
    assert!(is_app_themed(&mut themes, ()) == Ok(Answer::fail(WinError::SUCCESS, u32::from(asked))));
    assert!(is_theme_active(&mut themes, ()) == Ok(Answer::fail(WinError::SUCCESS, 1)));
    assert!(get_theme_app_properties(&mut themes, ()) == Ok(Answer::fail(WinError::SUCCESS, 3)));
}
