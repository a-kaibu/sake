//! テーマの有無を問う関数の純な規則の Kani の証明。

use super::Question;

/// IsAppThemed は前に呼んでいなければ FALSE、呼んでいれば TRUE。IsThemeActive は TRUE、GetThemeAppProperties は 3 で、前に
/// IsAppThemed を呼んだかに依らない。任意の問いと真偽。
#[kani::proof]
#[kani::unwind(1)]
fn uxtheme_app_themed_answer() {
    let asked: bool = kani::any();
    let question = match kani::any::<u8>() % 3 {
        0 => Question::AppThemed,
        1 => Question::ThemeActive,
        _ => Question::AppProperties,
    };
    let answer = super::answer(question, asked);
    match question {
        Question::AppThemed => assert_eq!(answer, u32::from(asked)),
        Question::ThemeActive => assert_eq!(answer, 1),
        Question::AppProperties => assert_eq!(answer, 3),
    }
}
