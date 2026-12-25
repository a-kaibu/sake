//! ChangeDisplaySettingsA の大きさの分け方の性質。

/// ChangeDisplaySettingsA の大きさの求めは、今と同じ大きさ、測った別の大きさ、一覧に無い大きさ、測っていない大きさの
/// どれかに分かれ、替えた先は求めた大きさになる。任意の大きさ。
#[kani::proof]
#[kani::unwind(15)]
fn user_display_request() {
    use crate::run::Screen;
    use crate::win::user32::display::switch::{Request, request};
    let size: (u32, u32) = kani::any();
    let now = if kani::any() { Screen::Xga } else { Screen::Hd };
    let is = |screen: Screen| (screen.size().0.cast_unsigned(), screen.size().1.cast_unsigned()) == size;
    match request(now, size) {
        Ok(Request::Same) => assert!(is(now)),
        Ok(Request::Switch(screen)) => assert!(screen != now && is(screen)),
        Ok(Request::Missing) => assert!(!is(Screen::Xga) && !is(Screen::Hd) && size != (640, 480) && size != (1920, 1080)),
        Err(case) => assert!(case == crate::win::cases::User32Case::UnmeasuredDisplaySize && !is(Screen::Xga) && !is(Screen::Hd)),
    }
}
