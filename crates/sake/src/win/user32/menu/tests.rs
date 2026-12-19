use super::{MENU_CHARS, text_width};
use crate::end::{End, Unsupported};
use crate::win::cases::{Case, User32Case};

/// 幅は Windows 実機で測った表 (guest/menu.golden) の文字だけから足し、表に無い文字のある名前は測っていない幅で
/// 並べずに拒む。
#[test]
fn a_name_with_an_unmeasured_char_is_refused() {
    let measured: Vec<u16> = MENU_CHARS.iter().take(3).map(|&(code, _)| code).collect();
    let sum: i32 = MENU_CHARS.iter().take(3).map(|&(_, advance)| i32::from(advance)).sum();
    assert_eq!(text_width(&measured), Ok(sum));
    let unmeasured = (0..=u16::MAX).find(|unit| MENU_CHARS.binary_search_by_key(unit, |&(code, _)| code).is_err()).unwrap_or(0);
    let mut name = measured;
    name.push(unmeasured);
    assert!(
        matches!(text_width(&name), Err(End::Unsupported(Unsupported::Api { case: Case::User32(User32Case::UnmeasuredCharWidth), .. }))),
        "{:?}",
        text_width(&name)
    );
}
