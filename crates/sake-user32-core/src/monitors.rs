//! モニターの問い合わせ: GetMonitorInfoA・W、MonitorFromRect、MonitorFromWindow と、画面との重なり。
//!
//! 全て Windows 実機 (guest/monitors.golden、CI の 1024x768 の画面一つ) で測った規則:
//! - 画面は一つで、その値は 0x00010001。他の値 (NULL も) は GetMonitorInfo で ERROR_INVALID_MONITOR_HANDLE。
//! - GetMonitorInfo は cbSize 40 (MONITORINFO) と 72 (MONITORINFOEXA)・104 (W) だけを受け、画面の矩形、作業の領域
//!   (SystemParametersInfoA の SPI_GETWORKAREA と同じ)、MONITORINFOF_PRIMARY を書く。装置名つきなら "\\.\DISPLAY1" を
//!   NUL まで書く (その後ろは書かない)。他の cbSize は ERROR_INVALID_PARAMETER で FALSE。
//! - MonitorFrom* の旗は 0 (無ければ NULL)・1 (主)・2 (近い) だけ。他は ERROR_INVALID_FLAGS で NULL。
//!   空の矩形 (右 <= 左 か 下 <= 上) は左上の点として扱い、空でない矩形は画面と重なれば画面。窓は窓の矩形
//!   (隠れていても) で決め、無い窓は ERROR_INVALID_WINDOW_HANDLE で NULL。NULL の窓は旗 0 で NULL、他は画面。
//!   旗は窓や矩形より先に確かめる。見つかったときも見つからないときも最後のエラーは変えない。

#[cfg(kani)]
mod proofs;
mod enumerate;
pub mod scale;

pub use self::enumerate::{EnumDisplayMonitors, Visit};
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_geom::{Point, Rect};
use sake_host::screen::Screen;
use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Coord, Flags, Hmonitor, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::rects::{empty, intersection};
use crate::stray::{Strays, missing};
use crate::windows::Windows;

/// この関数の借りる状態。
pub struct View<'a> {
    /// 画面の大きさ。
    pub screen: Screen,
    /// 作業の領域 (測っていない画面は `None`)。
    pub work: Option<Rect<i32>>,
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 表に無いハンドルの種類。
    pub strays: Strays<'a>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 唯一の画面の値 (Windows 実機の HMONITOR)。
pub const PRIMARY: u32 = 0x0001_0001;
/// MONITORINFO の cbSize。
const INFO_SIZE: u32 = 40;
/// MONITORINFOEXA の cbSize。
const INFO_EX_A_SIZE: u32 = 72;
/// MONITORINFOEXW の cbSize。
const INFO_EX_W_SIZE: u32 = 104;
/// MONITORINFOF_PRIMARY。
const FLAG_PRIMARY: u32 = 1;
/// szDevice に書く装置名 (NUL まで。W 版は同じ文字の UTF-16)。
const DEVICE: &[u8; 13] = b"\\\\.\\DISPLAY1\0";

/// 画面が見つからないときの扱い (MONITOR_DEFAULTTO*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Default {
    /// MONITOR_DEFAULTTONULL。
    Null,
    /// MONITOR_DEFAULTTOPRIMARY と MONITOR_DEFAULTTONEAREST (画面が一つなので同じ画面)。
    Screen,
}

/// GetMonitorInfo の書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InfoForm {
    /// MONITORINFO。
    Plain,
    /// 装置名も書く MONITORINFOEX。
    WithDevice,
}

/// cbSize `size` の形。
///
/// # 契約
/// - 拒む: 40 でも、A 版の 72 でも、W 版の 104 でもなければ `None` (ERROR_INVALID_PARAMETER)
/// - 後: 40 は装置名なし、A 版の 72 と W 版の 104 は装置名つき @test(sake::translated guest::monitors::the_translated_run_matches_windows) @test(sake::guests monitorw::the_default_host_matches_windows) @kani(user_monitor_info_form)
const fn info_form(encoding: Encoding, size: u32) -> Option<InfoForm> {
    match (encoding, size) {
        (Encoding::Ansi | Encoding::Wide, INFO_SIZE) => Some(InfoForm::Plain),
        (Encoding::Ansi, INFO_EX_A_SIZE) | (Encoding::Wide, INFO_EX_W_SIZE) => Some(InfoForm::WithDevice),
        (Encoding::Ansi | Encoding::Wide, _) => None,
    }
}

/// 旗の扱い。
///
/// # 契約
/// - 拒む: 0・1・2 の他なら `None`
/// - 後: 0 は Null、1 と 2 は Screen @test(sake::translated guest::monitors::the_translated_run_matches_windows)
const fn default_of(flags: u32) -> Option<Default> {
    match flags {
        0 => Some(Default::Null),
        1 | 2 => Some(Default::Screen),
        _ => None,
    }
}

/// 画面 `screen` の全体の長方形 (デスクトップのウィンドウとクライアントも同じ)。
///
/// # 契約
/// - 後: (0,0)-(SM_CXSCREEN,SM_CYSCREEN) (guest/desktopwin.golden の window・client) @test(sake::guests desktopwin::the_default_host_matches_windows)
#[must_use]
pub const fn screen_rect(screen: Screen) -> Rect<i32> {
    let sake_geom::Size { width: right, height: bottom } = screen.size();
    Rect { left: 0, top: 0, right, bottom }
}

/// 列挙と検索に共通する画面内の範囲。列挙では空を点に読み替えない。
///
/// # 契約
/// - 拒む: 画面との交差が空なら `None` @test(exhaustive_monitor_edges)
/// - 後: 画面と重なる部分 @test(exhaustive_monitor_edges)
#[must_use]
pub fn clipped(screen: Rect<i32>, rect: Rect<i32>) -> Option<Rect<i32>> {
    let overlap = intersection(rect, screen);
    (!empty(overlap)).then_some(overlap)
}

/// 矩形が画面と重なるか。空の矩形は左上の点が画面にあるか。
///
/// # 契約
/// - 後: 空でなければ画面との重なりが空でないか、空なら左上の点を画面が含むか @test(exhaustive_monitor_edges)
#[must_use]
pub fn on_screen(screen: Rect<i32>, rect: Rect<i32>) -> bool {
    if empty(rect) {
        screen.contains(Point { x: rect.left, y: rect.top })
    } else {
        clipped(screen, rect).is_some()
    }
}

/// 見つかったかと旗から、MonitorFrom* の答え (最後のエラーは変えない)。
///
/// # 契約
/// - 後: 見つかったか旗が Screen なら画面、他は NULL @test(sake::translated guest::monitors::the_translated_run_matches_windows)
const fn chosen(found: bool, default: Default) -> u32 {
    match (found, default) {
        (true, Default::Null | Default::Screen) | (false, Default::Screen) => PRIMARY,
        (false, Default::Null) => 0,
    }
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 旗 `flags` と見つかったかから MonitorFrom* の答え。
///
/// # 契約
/// - 拒む: 旗が 0・1・2 でなければ `None`
/// - 後: [`chosen`] の答え @test(a_window_or_rect_finds_the_screen_by_its_overlap)
#[must_use]
pub const fn chosen_for(found: bool, flags: u32) -> Option<u32> {
    match default_of(flags) {
        Some(default) => Some(chosen(found, default)),
        None => None,
    }
}

/// 旗を確かめ、見つかったかから答える。
const fn answer(found: bool, flags: Flags) -> Answer {
    match chosen_for(found, flags.0) {
        Some(monitor) => Answer::new(monitor),
        None => Answer::fail(WinError::INVALID_FLAGS, 0),
    }
}

impl View<'_> {
    /// A 版か W 版の GetMonitorInfo。
    fn info(&mut self, encoding: Encoding, (monitor, info): (Hmonitor, Va)) -> Result<Answer, Halt> {
        if monitor.0 != PRIMARY {
            return Ok(Answer::fail(WinError::INVALID_MONITOR_HANDLE, FALSE));
        }
        let size = u32::from_le_bytes(self.guest.read::<4>(info)?);
        let Some(form) = info_form(encoding, size) else {
            return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
        };
        let work = self.work.ok_or_else(|| refused(User32Case::UnmeasuredWorkArea))?;
        let mut bytes = Vec::with_capacity(100);
        bytes.extend_from_slice(&screen_rect(self.screen).bytes());
        bytes.extend_from_slice(&work.bytes());
        bytes.extend_from_slice(&FLAG_PRIMARY.to_le_bytes());
        match (form, encoding) {
            (InfoForm::Plain, _) => {}
            (InfoForm::WithDevice, Encoding::Ansi) => bytes.extend_from_slice(DEVICE),
            (InfoForm::WithDevice, Encoding::Wide) => bytes.extend(DEVICE.iter().flat_map(|&byte| u16::from(byte).to_le_bytes())),
        }
        self.guest.write(info.wrapping_add(4), &bytes)?;
        Ok(Answer::new(TRUE))
    }
}

/// `GetMonitorInfoA`。
///
/// # Errors
///
/// 読み書きできないと access violation。作業の領域を測っていない画面は扱わない。
///
/// # 契約
/// - 後: 画面でない値は ERROR_INVALID_MONITOR_HANDLE、受けない cbSize は ERROR_INVALID_PARAMETER で FALSE。他は矩形を書いて TRUE @test(the_info_is_written_for_the_measured_sizes) @test(sake::translated guest::monitors::the_translated_run_matches_windows)
pub fn get_monitor_info_a(mut state: View<'_>, args: (Hmonitor, Va)) -> Result<Answer, Halt> {
    state.info(Encoding::Ansi, args)
}

/// `GetMonitorInfoW`。
///
/// # Errors
///
/// [`get_monitor_info_a`] と同じ。
///
/// # 契約
/// - 後: 装置名を UTF-16 で書く [`get_monitor_info_a`] @test(the_info_is_written_for_the_measured_sizes) @test(sake::guests monitorw::the_default_host_matches_windows)
pub fn get_monitor_info_w(mut state: View<'_>, args: (Hmonitor, Va)) -> Result<Answer, Halt> {
    state.info(Encoding::Wide, args)
}

/// `MonitorFromRect`。
///
/// # Errors
///
/// 矩形を読めないと access violation。
///
/// # 契約
/// - 後: 旗が 0・1・2 でなければ ERROR_INVALID_FLAGS で NULL。他は矩形が [`on_screen`] かと旗の答え @test(a_window_or_rect_finds_the_screen_by_its_overlap) @test(sake::translated guest::monitors::the_translated_run_matches_windows)
pub fn monitor_from_rect(mut state: View<'_>, (rect, flags): (Va, Flags)) -> Result<Answer, Halt> {
    if default_of(flags.0).is_none() {
        return Ok(Answer::fail(WinError::INVALID_FLAGS, 0));
    }
    let [left, top, right, bottom] = state.guest.words::<4>(rect)?.map(u32::cast_signed);
    let found = on_screen(screen_rect(state.screen), Rect { left, top, right, bottom });
    Ok(answer(found, flags))
}

/// `MonitorFromPoint`。
///
/// # Errors
///
/// 失敗しない。
///
/// # 契約
/// - 後: 旗が 0・1・2 でなければ ERROR_INVALID_FLAGS で NULL。他は点が画面にあるかと旗の答え @test(a_point_finds_the_screen) @test(sake::translated guest::monitors::the_translated_run_matches_windows)
pub fn monitor_from_point(state: View<'_>, (x, y, flags): (Coord, Coord, Flags)) -> Result<Answer, Halt> {
    let found = screen_rect(state.screen).contains(Point { x: x.0, y: y.0 });
    Ok(answer(found, flags))
}

/// `MonitorFromWindow`。
///
/// # Errors
///
/// 開く一覧と IME のウィンドウは扱わない。
///
/// # 契約
/// - 後: 旗が 0・1・2 でなければ ERROR_INVALID_FLAGS で NULL。NULL の窓は旗の答え (見つからない)。無い窓は ERROR_INVALID_WINDOW_HANDLE で NULL。他は窓の矩形が [`on_screen`] かと旗の答え @test(a_window_or_rect_finds_the_screen_by_its_overlap) @test(sake::translated guest::monitors::the_translated_run_matches_windows)
pub fn monitor_from_window(state: View<'_>, (hwnd, flags): (Hwnd, Flags)) -> Result<Answer, Halt> {
    if default_of(flags.0).is_none() {
        return Ok(Answer::fail(WinError::INVALID_FLAGS, 0));
    }
    if hwnd.0 == 0 {
        return Ok(answer(false, flags));
    }
    let Some(window) = state.windows.get(&hwnd) else {
        return missing(&state.strays, hwnd, 0);
    };
    Ok(answer(on_screen(screen_rect(state.screen), window.window), flags))
}
