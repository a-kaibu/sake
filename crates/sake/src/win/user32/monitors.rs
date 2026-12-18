//! user32 の画面 (モニター) の関数: EnumDisplayMonitors・GetMonitorInfoA・MonitorFromPoint・MonitorFromRect・
//! MonitorFromWindow。
//!
//! 全て Windows 実機 (guest/monitors.golden、CI の 1024x768 の画面一つ) で測った規則:
//! - 画面は一つで、その値は 0x00010001。他の値 (NULL も) は GetMonitorInfoA で ERROR_INVALID_MONITOR_HANDLE。
//! - EnumDisplayMonitors (DC 無し) は画面の矩形と範囲の重なりが空でなければ呼び返しを一度 (画面、NULL、重なり、データ)
//!   呼び、呼び返しの答えをそのまま返す。重なりが空 (逆さの範囲も) なら呼ばずに TRUE。最後のエラーは変えない。
//! - GetMonitorInfoA は cbSize 40 (MONITORINFO) と 72 (MONITORINFOEXA) だけを受け、画面の矩形、作業の領域
//!   (SystemParametersInfoA の SPI_GETWORKAREA と同じ)、MONITORINFOF_PRIMARY を書く。72 なら装置名 "\\.\DISPLAY1" を
//!   NUL まで書く (その後ろは書かない)。他の cbSize は ERROR_INVALID_PARAMETER で FALSE。
//! - MonitorFrom* の旗は 0 (無ければ NULL)・1 (主)・2 (近い) だけ。他は ERROR_INVALID_FLAGS で NULL。
//!   空の矩形 (右 <= 左 か 下 <= 上) は左上の点として扱い、空でない矩形は画面と重なれば画面。窓は窓の矩形
//!   (隠れていても) で決め、無い窓は ERROR_INVALID_WINDOW_HANDLE で NULL。NULL の窓は旗 0 で NULL、他は画面。
//!   旗は窓や矩形より先に確かめる。見つかったときも見つからないときも最後のエラーは変えない。

use crate::guest::Va;
use crate::win::abi::{self, Guest};
use super::input::SCREEN;
use super::{Point, Rect, rects};
use crate::end::End;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// 画面の関数。
pub static APIS: [Api; 5] = [
    api!("user32", "EnumDisplayMonitors", enum_display_monitors, crate::win::api::FirstUse::BOTH),
    api!("user32", "GetMonitorInfoA", get_monitor_info_a),
    api!("user32", "MonitorFromPoint", monitor_from_point),
    api!("user32", "MonitorFromRect", monitor_from_rect),
    api!("user32", "MonitorFromWindow", monitor_from_window),
];

/// 唯一の画面の値 (Windows 実機の HMONITOR)。
pub const PRIMARY: u32 = 0x0001_0001;
/// MONITORINFO と MONITORINFOEXA の cbSize。
const INFO_SIZE: u32 = 40;
const INFO_EX_SIZE: u32 = 72;
/// MONITORINFOF_PRIMARY。
const FLAG_PRIMARY: u32 = 1;
/// MONITORINFOEXA の szDevice に書く装置名 (NUL まで)。
const DEVICE: &[u8; 13] = b"\\\\.\\DISPLAY1\0";

/// 画面が見つからないときの扱い (MONITOR_DEFAULTTO*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Default {
    /// MONITOR_DEFAULTTONULL。
    Null,
    /// MONITOR_DEFAULTTOPRIMARY と MONITOR_DEFAULTTONEAREST (画面が一つなので同じ画面)。
    Screen,
}

/// 旗の扱い。
///
/// # 契約
/// - 前: なし
/// - 拒む: 0・1・2 の他なら `None`
/// - 後: 0 は Null、1 と 2 は Screen @test(the_monitors_scenario_translated_matches_windows)
const fn default_of(flags: u32) -> Option<Default> {
    match flags {
        0 => Some(Default::Null),
        1 | 2 => Some(Default::Screen),
        _ => None,
    }
}

/// 画面の矩形。
///
/// # 契約
/// - 前: なし
/// - 後: (0, 0) から画面の大きさまで @test(the_monitors_scenario_translated_matches_windows)
pub(super) const fn screen() -> Rect {
    Rect { left: 0, top: 0, right: SCREEN.x, bottom: SCREEN.y }
}

/// 列挙と検索に共通する画面内の範囲。列挙では空を点に読み替えない。
///
/// # 契約
/// - 前: なし
/// - 拒む: 画面との交差が空なら `None` @test(exhaustive_monitor_edges)
/// - 後: 画面と重なる部分 @test(exhaustive_monitor_edges)
pub(super) fn clipped(rect: Rect) -> Option<Rect> {
    let edges = |r: Rect| [r.left, r.top, r.right, r.bottom];
    let overlap = rects::intersection(edges(rect), edges(screen()));
    let [left, top, right, bottom] = overlap;
    (!rects::empty(overlap)).then_some(Rect { left, top, right, bottom })
}

/// 矩形が画面と重なるか。空の矩形は左上の点が画面にあるか。
///
/// # 契約
/// - 前: なし
/// - 後: 空でなければ画面との重なりが空でないか、空なら左上の点を画面が含むか @test(exhaustive_monitor_edges)
pub(super) fn on_screen(rect: Rect) -> bool {
    if rects::empty([rect.left, rect.top, rect.right, rect.bottom]) {
        screen().contains(Point { x: rect.left, y: rect.top })
    } else {
        clipped(rect).is_some()
    }
}

/// 見つかったかと旗から、MonitorFrom* の答え (最後のエラーは変えない)。
///
/// # 契約
/// - 前: なし
/// - 後: 見つかったか旗が Screen なら画面、他は NULL @test(the_monitors_scenario_translated_matches_windows)
const fn chosen(found: bool, default: Default) -> u32 {
    match (found, default) {
        (true, Default::Null | Default::Screen) | (false, Default::Screen) => PRIMARY,
        (false, Default::Null) => 0,
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: DC を渡されたら `End` (呼び返しへ渡す DC を測っていない)。kome の失敗なら `End`
/// - 後: 画面と範囲 (NULL なら画面全体) の重なりが空でなければ、呼び返しを (画面、NULL、重なりの RECT、データ) で呼んでその答えを返す。空なら呼ばずに TRUE。最後のエラーは変えない。範囲を読めなければ access violation @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 範囲を読むために借りる。ゲストの状態は変えない
fn enum_display_monitors(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, clip, proc, data]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "EnumDisplayMonitors";
    if dc != 0 {
        return Err(unsupported(API, "DC を渡した列挙"));
    }
    let rect = if clip == 0 {
        screen()
    } else {
        match abi::read_value::<[u8; 16]>(win.core.process, env, Va::new(clip)).or_raise(at)? {
            Ok(bytes) => match clipped(Rect::from_bytes(bytes)) {
                Some(rect) => rect,
                None => return Ok(Reply::Return(TRUE)),
            },
            Err(reply) => return Ok(reply),
        }
    };
    let args = vec![Arg::Value(PRIMARY), Arg::Value(0), Arg::Block(rect.bytes().to_vec()), Arg::Value(data)];
    Ok(Reply::Call(Callback { target: proc, args, then: Then::Result }))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 画面でない値なら ERROR_INVALID_MONITOR_HANDLE で FALSE。cbSize が 40 か 72 でなければ ERROR_INVALID_PARAMETER で FALSE。他は画面の矩形・作業の領域・MONITORINFOF_PRIMARY (72 なら装置名も NUL まで) を書いて TRUE (最後のエラーは変えない)。読み書きできなければ access violation @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーか中身を書く途中で止まる
fn get_monitor_info_a(win: &mut Windows, env: &mut Env<'_>, at: At, [monitor, info]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetMonitorInfoA";
    if monitor != PRIMARY {
        return win.fail(env, at.thread, WinError::INVALID_MONITOR_HANDLE, FALSE);
    }
    let size = match abi::read_value::<[u8; 4]>(win.core.process, env, Va::new(info)).or_raise(at)? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    if size != INFO_SIZE && size != INFO_EX_SIZE {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, FALSE);
    }
    let work = super::spi::work_area().ok_or(unsupported(API, "測っていない作業の領域"))?;
    let mut bytes = Vec::with_capacity(52);
    bytes.extend_from_slice(&screen().bytes());
    bytes.extend_from_slice(&work.bytes());
    bytes.extend_from_slice(&FLAG_PRIMARY.to_le_bytes());
    if size == INFO_EX_SIZE {
        bytes.extend_from_slice(DEVICE);
    }
    match abi::write_bytes(win.core.process, env, Va::new(info.wrapping_add(4)), &bytes).or_raise(at)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// 旗を確かめ、見つかったかから答える。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 旗が 0・1・2 でなければ ERROR_INVALID_FLAGS で NULL。他は [`chosen`] (最後のエラーは変えない) @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn answer(win: &mut Windows, env: &mut Env<'_>, at: At, found: bool, flags: u32) -> Result<Reply, End> {
    match default_of(flags) {
        Some(default) => Ok(Reply::Return(chosen(found, default))),
        None => win.fail(env, at.thread, WinError::INVALID_FLAGS, 0),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 点が画面にあるかと旗から [`answer`] @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn monitor_from_point(win: &mut Windows, env: &mut Env<'_>, at: At, [x, y, flags]: [u32; 3]) -> Result<Reply, End> {
    let found = screen().contains(Point { x: x.cast_signed(), y: y.cast_signed() });
    answer(win, env, at, found, flags)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 旗が 0・1・2 でなければ ERROR_INVALID_FLAGS で NULL。他は矩形が [`on_screen`] かと旗から [`answer`]。読めなければ access violation @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn monitor_from_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, flags]: [u32; 2]) -> Result<Reply, End> {
    if default_of(flags).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_FLAGS, 0);
    }
    match abi::read_value::<[u8; 16]>(win.core.process, env, Va::new(rect)).or_raise(at)? {
        Ok(bytes) => answer(win, env, at, on_screen(Rect::from_bytes(bytes)), flags),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 旗が 0・1・2 でなければ (無い窓でも) ERROR_INVALID_FLAGS で NULL。NULL の窓は旗から [`answer`] (見つからない)。無い窓は ERROR_INVALID_WINDOW_HANDLE で NULL。他は窓の矩形が [`on_screen`] かと旗から [`answer`] @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn monitor_from_window(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, flags]: [u32; 2]) -> Result<Reply, End> {
    if default_of(flags).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_FLAGS, 0);
    }
    if hwnd == 0 {
        return answer(win, env, at, false, flags);
    }
    let Some(window) = win.user32.window(hwnd) else {
        return win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, 0);
    };
    let found = on_screen(window.window);
    answer(win, env, at, found, flags)
}
