//! マウスのメッセージの宛先を決める規則。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::user32::control::Mouse;
use crate::win::user32::family::WS_DISABLED;
use crate::win::user32::{Hwnd, Point, Role, User};

use super::{INPUT, MK_LBUTTON, MK_MBUTTON, MK_RBUTTON};

/// マウスのボタン。
const BUTTONS: u32 = MK_LBUTTON | MK_RBUTTON | MK_MBUTTON;

/// マウスのメッセージの宛先: 点の下にこのアプリのウィンドウがあるか、ボタンの出来事 (`button`) かボタンを押している
/// 間は SetCapture のウィンドウ (捕まえた印つき)。捕まえていなければ点の下の見えるウィンドウ。Windows 実機: ボタンを
/// 押していなければ、他のアプリの上の動きは捕まえたウィンドウへ届かない (guest/capture.golden)。
///
/// # 契約
/// - 拒む: 捕まえておらず、点が見える子の上なら `End`。宛先が無ければ `None`
/// - 後: 捕まえたウィンドウと `true`、または点の下の最も前の見えるウィンドウと `false` @test(the_capture_scenario_translated_matches_windows) @test(a_point_over_a_shown_child_finds_its_window)
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn mouse_target(user: &User, pt: Point, button: bool) -> Result<Option<(Hwnd, bool)>, End> {
    let (capture, under) = (user.desktop.capture, user.window_at(pt));
    let child = capture.is_none() && under.is_some_and(|hwnd| over_child(user, hwnd, pt));
    aim(capture, under, button || user.desktop.mk() & BUTTONS != 0, child).map_err(|case| unsupported(INPUT, case))
}

/// マウスのメッセージの宛先を、捕まえたウィンドウ `capture`、点の下のウィンドウ `under`、ボタンの出来事か押している間か (`held`)、
/// 点が `under` の見える子の上か (`child`) から決める。
///
/// # 契約
/// - 拒む: 捕まえておらず `child` なら MouseOverChild
/// - 後: 捕まえていて、`under` があるか `held` なら捕まえたウィンドウと `true`。捕まえていなければ `under` と `false`。他は `None` @kani(user_mouse_aim)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Option<Hwnd>, Option<Hwnd>, bool, bool) -> Result<Option<(Hwnd, bool)>, User32Case>)]
pub(in crate::win::user32) const fn aim(capture: Option<Hwnd>, under: Option<Hwnd>, held: bool, child: bool) -> Result<Option<(Hwnd, bool)>, User32Case> {
    match (capture, under) {
        (Some(hwnd), Some(_)) => Ok(Some((hwnd, true))),
        (Some(hwnd), None) if held => Ok(Some((hwnd, true))),
        (Some(_) | None, None) => Ok(None),
        (None, Some(_)) if child => Err(User32Case::MouseOverChild),
        (None, Some(hwnd)) => Ok(Some((hwnd, false))),
    }
}

/// 点 `pt` がウィンドウ `hwnd` の見える子の上か (マウスを受ける子は [`User::window_at`] が先に降り、マウスを通す子と止めた子は親が受けるので、残るのは受け方を測っていない子)。
///
/// # 契約
/// - 拒む: マウスを通す Static と止めた子の他の、見える子のどれの上でもなければ偽
/// - 後: 点を含む長方形の、マウスを通さず止めてもいない見える子があれば真 @test(a_point_over_a_shown_child_finds_its_window) @test(sake::guests ctlinput::the_default_host_matches_windows)
fn over_child(user: &User, hwnd: Hwnd, pt: Point) -> bool {
    user.window(hwnd.0).is_some_and(|parent| parent.children.iter().any(|child| user.window(child.0).is_some_and(|window| {
        let passed = match &window.role {
            Role::Guest => window.style & WS_DISABLED != 0,
            Role::Control(control) => match control.kind.mouse(window.style) {
                Mouse::Through | Mouse::Stopped => true,
                Mouse::Takes | Mouse::Unmeasured => false,
            },
            Role::Dialog(_) | Role::Screen => false,
        };
        window.visible && !passed && window.window.contains(pt.x, pt.y)
    })))
}
