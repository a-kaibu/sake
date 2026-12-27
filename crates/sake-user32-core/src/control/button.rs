//! 押しボタンとチェックボックスの、押し方の状態の移り変わり。
//!
//! Windows 実機 (guest/ctlpaint.golden・guest/ctlinput.golden・guest/dlgspy.golden) の順:
//! - WM_LBUTTONDOWN・WM_LBUTTONDBLCLK とスペースの WM_KEYDOWN は、フォーカスが無ければ移し、マウスを捕まえて、自分へ BM_SETSTATE を送る。
//! - WM_LBUTTONUP とスペースの WM_KEYUP は捕まえを終える。押した形なら BM_SETSTATE (0) を、自動のチェックボックスならさらに BM_SETCHECK
//!   (逆の印) を自分へ送り、捕まえをやめて WM_CAPTURECHANGED を受け、親へ WM_COMMAND を送る。点がボタンの外でも、押した形のままなら同じ。
//! - 左のボタンで捕まえている間の WM_MOUSEMOVE は、点が中かを BM_SETSTATE で自分へ送る。

#[cfg(test)]
mod tests;

use sake_geom::Size;

use super::{Hold, Kind};
use crate::cases::User32Case;
use crate::look::Mark;

/// ボタンが受けるマウスとキーの動き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// WM_MOUSEMOVE。点がボタンの中か。
    Move {
        /// 中か。
        inside: bool,
    },
    /// WM_LBUTTONDOWN と WM_LBUTTONDBLCLK。
    LeftDown {
        /// 中か。
        inside: bool,
    },
    /// WM_LBUTTONUP。
    LeftUp,
    /// WM_KEYDOWN。
    KeyDown {
        /// スペースのキーか。
        space: bool,
    },
    /// WM_KEYUP。
    KeyUp {
        /// スペースのキーか。
        space: bool,
    },
}

/// ボタンの今の押し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    /// 押した形か。
    pub pressed: bool,
    /// マウスの捕まえ方。
    pub hold: Option<Hold>,
}

/// ボタンの印とフォーカス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marked {
    /// 印があるか。
    pub checked: bool,
    /// フォーカスがあるか。
    pub focus: bool,
}

/// ボタンの周りの事情。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Around {
    /// 見えるか。
    pub shown: bool,
    /// 使えるか (WS_DISABLED が無い)。
    pub enabled: bool,
    /// 他のウィンドウがマウスを捕まえているか。
    pub captured_elsewhere: bool,
}

/// ボタンがすること。順に実行する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// マウスを捕まえる。
    Capture(Hold),
    /// フォーカスを移す。
    Focus,
    /// 自分へ BM_SETSTATE を送る。
    SetState(bool),
    /// 自分へ BM_SETCHECK を送る。
    SetCheck(bool),
    /// 組の他のラジオボタンの印を外す。
    UncheckOthers,
    /// 捕まえをやめる。
    Release,
    /// 自分へ WM_CAPTURECHANGED を送る。
    CaptureChanged,
    /// 親へ WM_COMMAND を送る。
    Clicked,
}

/// 押し始め。
fn press(hold: Hold, down: bool) -> Vec<Act> {
    vec![Act::Capture(hold), Act::Focus, Act::SetState(down)]
}

/// 捕まえを終えるときにすること。
///
/// # 契約
/// - 後: 押した形なら状態を戻し、自動のチェックボックスは印を替え (四角は反転、丸は付けて組の他を外す)、捕まえをやめ、押した形なら知らせる。形が戻っていれば捕まえをやめるだけ @test(a_release_notifies_only_from_the_pressed_shape) @test(sake::guests dlgspy::the_default_host_matches_windows)
#[must_use]
pub fn release(kind: &Kind, pressed: bool) -> Vec<Act> {
    let mut acts = Vec::new();
    if pressed {
        acts.push(Act::SetState(false));
        if let Kind::CheckBox { automatic: true, checked, mark } = kind {
            let next = match mark {
                Mark::Tick => !*checked,
                Mark::Dot => true,
            };
            acts.push(Act::SetCheck(next));
            if *mark == Mark::Dot {
                acts.push(Act::UncheckOthers);
            }
        }
    }
    acts.extend([Act::Release, Act::CaptureChanged]);
    if pressed {
        acts.push(Act::Clicked);
    }
    acts
}

/// マウスかスペースのキーの動きで、ボタンがすること。
///
/// # 契約
/// - 拒む: 見えないボタン、使えないか他のウィンドウが捕まえている間のボタン、捕まえている間の測っていない動きならその場合 (WM_MOUSEMOVE は拒まない)
/// - 後: モジュールの説明の順。関わらない動きは空 @test(every_gesture_follows_the_capture) @test(sake::guests ctlinput::the_default_host_matches_windows) @test(sake::guests dlgspy::the_default_host_matches_windows)
pub fn gesture(kind: &Kind, Press { pressed, hold }: Press, Around { shown, enabled, captured_elsewhere }: Around, gesture: Gesture) -> Result<Vec<Act>, User32Case> {
    if let Gesture::Move { inside } = gesture {
        return Ok(if hold == Some(Hold::Mouse) { vec![Act::SetState(inside)] } else { Vec::new() });
    }
    if !shown {
        return Err(User32Case::HiddenButtonClick);
    }
    if !enabled || captured_elsewhere {
        return Err(User32Case::DisabledButtonPress);
    }
    match (gesture, hold) {
        (Gesture::LeftDown { inside }, None) => Ok(press(Hold::Mouse, inside)),
        (Gesture::KeyDown { space: true }, None) => Ok(press(Hold::Key, true)),
        (Gesture::LeftUp, Some(Hold::Mouse)) | (Gesture::KeyUp { space: true }, Some(Hold::Key)) => Ok(release(kind, pressed)),
        (Gesture::Move { .. } | Gesture::LeftUp | Gesture::KeyDown { .. } | Gesture::KeyUp { .. }, None) => Ok(Vec::new()),
        (Gesture::Move { .. } | Gesture::LeftDown { .. } | Gesture::LeftUp | Gesture::KeyDown { .. } | Gesture::KeyUp { .. }, Some(_)) => Err(User32Case::HeldButtonInput),
    }
}

/// BM_GETSTATE の答え (Windows 実機 guest/ctlinput.golden と guest/dlgspy.golden の now の行)。
///
/// # 契約
/// - 後: 印 (1)・押した形 (4)・フォーカス (8)・捕まえ方 (キーは 0x20、マウスは 0x60) の和 @kani(user_button_state) @test(sake::guests ctlinput::the_default_host_matches_windows) @test(sake::guests dlgspy::the_default_host_matches_windows)
#[must_use]
pub const fn state_word(Marked { checked, focus }: Marked, press: Press) -> u32 {
    let held = match press.hold {
        Some(Hold::Mouse) => 0x60,
        Some(Hold::Key) => 0x20,
        None => 0,
    };
    held | (if checked { 0x01 } else { 0 }) | (if press.pressed { 0x04 } else { 0 }) | (if focus { 0x08 } else { 0 })
}

/// マウスの引数 `lparam` の点が、大きさ (`width`, `height`) のクライアントの中か。
///
/// # 契約
/// - 後: 符号つき 16 ビットの x と y が共に 0 以上で大きさより小さければ真 @kani(user_button_point)
#[must_use]
pub fn point_inside(lparam: u32, Size { width, height }: Size<u32>) -> bool {
    let [x0, x1, y0, y1] = lparam.to_le_bytes();
    let (x, y) = (u16::from_le_bytes([x0, x1]), u16::from_le_bytes([y0, y1]));
    x < 0x8000 && y < 0x8000 && u32::from(x) < width && u32::from(y) < height
}
