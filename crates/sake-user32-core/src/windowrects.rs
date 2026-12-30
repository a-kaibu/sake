//! ウィンドウの長方形と座標の変換、メニューの欄を尋ねる関数 (user32 の `GetWindowRect`・`GetClientRect`・`ClientToScreen`・
//! `ScreenToClient`・`GetMenu`)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect};
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::rects::at_origin;
use crate::stray::{Strays, missing};
use crate::window::{Family, Window};
use crate::windowmenu::WindowMenus;
use crate::windows::Windows;

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// デスクトップのウィンドウ。
    pub desktop: Hwnd,
    /// 画面の全体 (デスクトップの長方形)。
    pub screen: Rect<i32>,
    /// ウィンドウの行のメニュー。
    pub menus: &'a WindowMenus,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// GetMenu の答え: 家族の中の位置 `family` と付けたメニュー `menu` から。
///
/// 子のウィンドウはメニューの欄が子の番号 (Windows 実機 guest/childmenu.golden の getmenu)。
///
/// # 契約
/// - 後: 子のウィンドウは子の番号、他は付けたメニュー (無ければ 0) @kani(user_get_menu_field) @test(sake::guests childmenu::the_default_host_matches_windows)
#[must_use]
pub fn menu_field(family: Family, menu: Option<u32>) -> u32 {
    match family {
        Family::Child { id, .. } => id,
        Family::Top | Family::Owned { .. } => menu.absent(Absent::Unset, 0),
    }
}

/// `hwnd` の長方形 (`pick` が選ぶ) を `out` に書く。
fn put_rect(view: &mut View<'_>, hwnd: Hwnd, out: Va, pick: fn(&Window) -> Rect<i32>) -> Result<Answer, Halt> {
    let picked = if hwnd == view.desktop {
        view.screen
    } else {
        let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, FALSE) };
        pick(window)
    };
    view.guest.write(out, &picked.bytes())?;
    Ok(Answer::new(TRUE))
}

/// 画面の座標のウィンドウの長方形を書いて TRUE。
///
/// # Errors
///
/// 書けなければ access violation。
///
/// # 契約
/// - 後: デスクトップは画面の全体を書いて TRUE (guest/desktopwin.golden)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(the_desktop_is_the_screen) @test(sake::guests desktopwin::the_default_host_matches_windows)
pub fn get_window_rect(mut view: View<'_>, (hwnd, out): (Hwnd, Va)) -> Result<Answer, Halt> {
    put_rect(&mut view, hwnd, out, |window| window.window)
}

/// 左上を 0,0 にしたクライアントの長方形を書いて TRUE。
///
/// # Errors
///
/// 書けなければ access violation。
///
/// # 契約
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。枠より小さい窓の裏返ったクライアントは、右と下が負 (guest/rebar.golden の created) @test(a_client_rect_starts_at_the_origin) @test(sake::guests desktopwin::the_default_host_matches_windows)
pub fn get_client_rect(mut view: View<'_>, (hwnd, out): (Hwnd, Va)) -> Result<Answer, Halt> {
    put_rect(&mut view, hwnd, out, |window| at_origin(window.client()))
}

/// 点を読み、`convert` して書く。
fn move_point(view: &mut View<'_>, hwnd: Hwnd, at: Va, convert: fn(Rect<i32>, Point<i32>) -> Point<i32>) -> Result<Answer, Halt> {
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, FALSE) };
    let [x, y] = view.guest.words::<2>(at)?.map(u32::cast_signed);
    let moved = convert(window.client(), Point { x, y });
    let bytes: Vec<u8> = [moved.x, moved.y].iter().flat_map(|side| side.to_le_bytes()).collect();
    view.guest.write(at, &bytes)?;
    Ok(Answer::new(TRUE))
}

/// 点にクライアントの左上の画面の座標を足して TRUE。
///
/// # Errors
///
/// 読み書きできなければ access violation。
///
/// # 契約
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない) @test(a_point_round_trips) @test(sake::guests desktopwin::the_default_host_matches_windows)
pub fn client_to_screen(mut view: View<'_>, (hwnd, point): (Hwnd, Va)) -> Result<Answer, Halt> {
    move_point(&mut view, hwnd, point, Rect::to_screen)
}

/// 点からクライアントの左上の画面の座標を引いて TRUE。
///
/// # Errors
///
/// 読み書きできなければ access violation。
///
/// # 契約
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない) @test(a_point_round_trips) @test(sake::guests desktopwin::the_default_host_matches_windows)
pub fn screen_to_client(mut view: View<'_>, (hwnd, point): (Hwnd, Va)) -> Result<Answer, Halt> {
    move_point(&mut view, hwnd, point, Rect::to_client)
}

/// `GetMenu`。
///
/// # 契約
/// - 後: あるウィンドウには作成に渡したメニュー (無ければ 0。子のウィンドウは子の番号)。最後のエラーは変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(a_child_answers_its_id) @test(sake::guests childmenu::the_default_host_matches_windows)
pub fn get_menu(view: View<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, 0) };
    Ok(Answer::new(menu_field(window.family, view.menus.handle(hwnd))))
}
