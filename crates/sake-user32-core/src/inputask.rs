//! 入力の状態を尋ねる関数 (user32 の `GetKeyState`・`GetAsyncKeyState`・`GetCursorPos`・`GetActiveWindow`・`GetForegroundWindow`・
//! `PtInRect`)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_geom::{Point, Rect};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Coord, Hwnd, VirtualKey};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::dialog::end::OTHER_APP_WINDOW;
use crate::inputcase::InputCase;
use sake_input_core::key::Vk;
use crate::keys::Keys;
use crate::windows::Windows;

/// 前面のウィンドウを尋ねる状態。
pub struct Foreground {
    /// 別のスレッドのウィンドウが前面へ来る途中か。
    pub coming: bool,
    /// ホストのウィンドウがフォーカスを持つか。
    pub focused: bool,
    /// 前面のウィンドウ (このプロセスの)。
    pub front: Option<Hwnd>,
}

/// 活性のウィンドウを尋ねる状態。
pub struct Active<'a> {
    /// 活性のウィンドウ。
    pub active: Option<Hwnd>,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 呼んだスレッド。
    pub thread: kome::ThreadId,
}

/// 仮想キーを 8 ビットにする。
fn narrow(vk: VirtualKey) -> Result<Vk, Halt> {
    u8::try_from(vk.0).map(Vk).map_err(|_| Halt::Refused(Case::from(InputCase::VirtualKeyAbove255)))
}

/// `GetKeyState`: 呼んだスレッドの列が見たキーの状態 (列が無ければ 0)。
///
/// # Errors
///
/// 256 以上の仮想キー。
///
/// # 契約
/// - 後: 押した印と切り替えの印。最後のエラーは変えない @test(a_key_without_a_queue_is_up) @test(sake::guests kbstate::the_default_host_matches_windows)
pub fn get_key_state(keys: Option<&Keys>, (vk,): (VirtualKey,)) -> Result<Answer, Halt> {
    let vk = narrow(vk)?;
    Ok(Answer::new(keys.map(|keys| keys.key_state(vk)).absent(Absent::NotFound, 0)))
}

/// `GetAsyncKeyState`。
///
/// # Errors
///
/// 256 以上の仮想キー。
///
/// # 契約
/// - 後: [`Keys::async_state`] の答え @test(a_press_is_reported_once) @test(sake::guests kbstate::the_default_host_matches_windows)
pub fn get_async_key_state(keys: &mut Keys, (vk,): (VirtualKey,)) -> Result<Answer, Halt> {
    let vk = narrow(vk)?;
    Ok(Answer::new(keys.async_state(vk)))
}

/// カーソルの位置を POINT に書いて TRUE。
///
/// # Errors
///
/// 書けなければ access violation。
///
/// # 契約
/// - 後: 位置を書いて TRUE @test(the_cursor_is_written) @test(sake::guests showcursor::the_default_host_matches_windows)
pub fn get_cursor_pos((at, mut guest): (Point<i32>, Guest<'_>), (point,): (Va,)) -> Result<Answer, Halt> {
    let bytes: Vec<u8> = [at.x, at.y].iter().flat_map(|side| side.to_le_bytes()).collect();
    guest.write(point, &bytes)?;
    Ok(Answer::new(TRUE))
}

/// GetActiveWindow の答え: 活性のウィンドウ `active` を呼んだスレッドが作ったか (`own`)。
///
/// # 契約
/// - 後: 呼んだスレッドの活性のウィンドウのハンドル、他は NULL @test(sake::guests dxmenu::the_default_host_matches_windows) @kani(user_active_word)
const fn active_word(active: Option<Hwnd>, own: bool) -> u32 {
    match active {
        Some(hwnd) if own => hwnd.0,
        Some(_) | None => 0,
    }
}

/// `GetActiveWindow`。
///
/// # 契約
/// - 後: 活性のウィンドウを呼んだスレッドが作っていればそのハンドル、他は NULL。最後のエラーは変えない @test(only_the_callers_active_window_is_told) @test(sake::guests dxmenu::the_default_host_matches_windows)
pub fn get_active_window(view: Active<'_>, (): ()) -> Result<Answer, Halt> {
    let own = view.active.is_some_and(|hwnd| view.windows.get(&hwnd).is_some_and(|window| window.thread == view.thread));
    Ok(Answer::new(active_word(view.active, own)))
}

/// `GetForegroundWindow`。
///
/// # Errors
///
/// ホストのウィンドウがフォーカスを持たないか、別のスレッドのウィンドウが前面へ来る途中。
///
/// # 契約
/// - 後: 前面のウィンドウ。無ければ他のアプリのウィンドウ (Windows 実機 guest/sdlwindow.golden) @test(the_front_window_or_another_apps) @test(sake::guests otherwin::the_default_host_matches_windows)
pub fn get_foreground_window(view: Foreground, (): ()) -> Result<Answer, Halt> {
    // 別のスレッドのウィンドウを前面にしてから、そのスレッドが活性にするまでの答えは測っていない。
    if view.coming {
        return Err(Halt::Refused(Case::from(User32Case::ForegroundComing)));
    }
    if !view.focused {
        return Err(Halt::Refused(Case::from(User32Case::OtherAppWindowForeground)));
    }
    Ok(Answer::new(view.front.map(|hwnd| hwnd.0).absent(Absent::Unset, OTHER_APP_WINDOW)))
}

/// `PtInRect`: 点が長方形の中 (左と上の辺を含み、右と下の辺を含まない) か。
///
/// # Errors
///
/// 読めなければ access violation。
///
/// # 契約
/// - 後: 中なら TRUE、外か空の長方形か NULL なら FALSE @test(a_point_is_inside_the_half_open_rect)
pub fn pt_in_rect(mut guest: Guest<'_>, (rect, x, y): (Va, Coord, Coord)) -> Result<Answer, Halt> {
    if rect.get() == 0 {
        return Ok(Answer::new(FALSE));
    }
    let [left, top, right, bottom] = guest.words::<4>(rect)?.map(u32::cast_signed);
    let inside = Rect { left, top, right, bottom }.contains(Point { x: x.0, y: y.0 });
    Ok(Answer::new(if inside { TRUE } else { FALSE }))
}
