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

use crate::win::args::{Coord, Flags, Hdc, Hmonitor, Param};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::Hwnd;
use crate::win::user32::User;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use super::desktop::desktop_rect;
use super::{Encoding, Rect, rects};
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::error::WinError;
use crate::win::Reply;

/// 画面の関数。
pub static APIS: [Api; 6] = [
    api!(User32, "EnumDisplayMonitors", typed enum_display_monitors, crate::win::api::FirstUse::BOTH),
    api!(User32, "GetMonitorInfoA", typed get_monitor_info_a),
    api!(User32, "GetMonitorInfoW", typed get_monitor_info_w),
    api!(User32, "MonitorFromPoint", typed monitor_from_point),
    api!(User32, "MonitorFromRect", typed monitor_from_rect),
    api!(User32, "MonitorFromWindow", typed monitor_from_window),
];

/// 唯一の画面の値 (Windows 実機の HMONITOR)。
pub const PRIMARY: u32 = 0x0001_0001;
/// MONITORINFO・MONITORINFOEXA・MONITORINFOEXW の cbSize。
const INFO_SIZE: u32 = 40;
const INFO_EX_A_SIZE: u32 = 72;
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
/// - 後: 40 は装置名なし、A 版の 72 と W 版の 104 は装置名つき @test(the_monitors_scenario_translated_matches_windows) @test(sake::guests monitorw::the_default_host_matches_windows) @kani(user_monitor_info_form)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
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
/// - 後: 0 は Null、1 と 2 は Screen @test(the_monitors_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
const fn default_of(flags: u32) -> Option<Default> {
    match flags {
        0 => Some(Default::Null),
        1 | 2 => Some(Default::Screen),
        _ => None,
    }
}

/// 列挙と検索に共通する画面内の範囲。列挙では空を点に読み替えない。
///
/// # 契約
/// - 拒む: 画面との交差が空なら `None` @test(exhaustive_monitor_edges)
/// - 後: 画面と重なる部分 @test(exhaustive_monitor_edges)
pub(super) fn clipped(screen: Rect, rect: Rect) -> Option<Rect> {
    let edges = |r: Rect| [r.left, r.top, r.right, r.bottom];
    let overlap = rects::intersection(edges(rect), edges(screen));
    let [left, top, right, bottom] = overlap;
    (!rects::empty(overlap)).then_some(Rect { left, top, right, bottom })
}

/// 矩形が画面と重なるか。空の矩形は左上の点が画面にあるか。
///
/// # 契約
/// - 後: 空でなければ画面との重なりが空でないか、空なら左上の点を画面が含むか @test(exhaustive_monitor_edges)
pub(super) fn on_screen(screen: Rect, rect: Rect) -> bool {
    if rects::empty([rect.left, rect.top, rect.right, rect.bottom]) {
        screen.contains(rect.left, rect.top)
    } else {
        clipped(screen, rect).is_some()
    }
}

/// 見つかったかと旗から、MonitorFrom* の答え (最後のエラーは変えない)。
///
/// # 契約
/// - 後: 見つかったか旗が Screen なら画面、他は NULL @test(the_monitors_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
const fn chosen(found: bool, default: Default) -> u32 {
    match (found, default) {
        (true, Default::Null | Default::Screen) | (false, Default::Screen) => PRIMARY,
        (false, Default::Null) => 0,
    }
}

/// # 契約
/// - 拒む: DC を渡されたら `End` (呼び返しへ渡す DC を測っていない)。kome の失敗なら `End`
/// - 後: 画面と範囲 (NULL なら画面全体) の重なりが空でなければ、呼び返しを (画面、NULL、重なりの RECT、データ) で呼んでその答えを返す。空なら呼ばずに TRUE。最後のエラーは変えない。範囲を読めなければ access violation @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Va, Va, Param)) -> Result<Reply, End>)]
fn enum_display_monitors(ctx: &mut Ctx<'_, '_, User>, (dc, clip, proc, data): (Hdc, Va, Va, Param)) -> Result<Reply, End> {
    const API: &str = "EnumDisplayMonitors";
    if dc.0 != 0 {
        return Err(unsupported(API, User32Case::EnumWithDc));
    }
    let screen = desktop_rect(ctx.dll().desktop.screen);
    let rect = if clip.get() == 0 {
        screen
    } else {
        match ctx.read_or_raise::<Rect>(clip)? {
            Ok(rect) => match clipped(screen, rect) {
                Some(rect) => rect,
                None => return Ok(Reply::Return(TRUE)),
            },
            Err(reply) => return Ok(reply),
        }
    };
    let args = vec![Arg::Value(PRIMARY), Arg::Value(0), Arg::Block(rect.bytes().to_vec()), Arg::Value(data.0)];
    Ok(Reply::Call(Callback { target: proc.get(), args, then: Then::Result }))
}

/// # 契約
/// - 拒む: [`get_monitor_info`] の拒む引数なら `End`
/// - 後: A 版の [`get_monitor_info`] @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_monitor_info`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmonitor, Va)) -> Result<Reply, End>)]
fn get_monitor_info_a(ctx: &mut Ctx<'_, '_, User>, args: (Hmonitor, Va)) -> Result<Reply, End> {
    get_monitor_info(ctx, "GetMonitorInfoA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`get_monitor_info`] の拒む引数なら `End`
/// - 後: W 版の [`get_monitor_info`] @test(sake::guests monitorw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_monitor_info`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hmonitor, Va)) -> Result<Reply, End>)]
fn get_monitor_info_w(ctx: &mut Ctx<'_, '_, User>, args: (Hmonitor, Va)) -> Result<Reply, End> {
    get_monitor_info(ctx, "GetMonitorInfoW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 画面でない値なら ERROR_INVALID_MONITOR_HANDLE で FALSE。cbSize が [`info_form`] の受ける値でなければ ERROR_INVALID_PARAMETER で FALSE。他は画面の矩形・作業の領域・MONITORINFOF_PRIMARY (装置名つきの形なら装置名も NUL まで) を書いて TRUE (最後のエラーは変えない)。読み書きできなければ access violation @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか中身を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (Hmonitor, Va)) -> Result<Reply, End>)]
fn get_monitor_info(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (monitor, info): (Hmonitor, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    if monitor.0 != PRIMARY {
        return ctx.fail(WinError::INVALID_MONITOR_HANDLE, FALSE);
    }
    let size = match ctx.read_or_raise::<[u8; 4]>(info)? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let Some(form) = info_form(encoding, size) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    let screen = ctx.dll().desktop.screen;
    let work = super::spi::work_area(screen).ok_or(unsupported(api, User32Case::UnmeasuredWorkArea))?;
    let mut bytes = Vec::with_capacity(100);
    bytes.extend_from_slice(&desktop_rect(screen).bytes());
    bytes.extend_from_slice(&work.bytes());
    bytes.extend_from_slice(&FLAG_PRIMARY.to_le_bytes());
    match (form, encoding) {
        (InfoForm::Plain, _) => {}
        (InfoForm::WithDevice, Encoding::Ansi) => bytes.extend_from_slice(DEVICE),
        (InfoForm::WithDevice, Encoding::Wide) => bytes.extend(DEVICE.iter().flat_map(|&byte| u16::from(byte).to_le_bytes())),
    }
    match abi::write_bytes(ctx.core().process, ctx.env(), info.wrapping_add(4), &bytes).or_raise(at)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// 旗を確かめ、見つかったかから答える。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 旗が 0・1・2 でなければ ERROR_INVALID_FLAGS で NULL。他は [`chosen`] (最後のエラーは変えない) @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, bool, u32) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, User>, found: bool, flags: u32) -> Result<Reply, End> {
    match default_of(flags) {
        Some(default) => Ok(Reply::Return(chosen(found, default))),
        None => ctx.fail(WinError::INVALID_FLAGS, 0),
    }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 点が画面にあるかと旗から [`answer`] @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Coord, Coord, Flags)) -> Result<Reply, End>)]
fn monitor_from_point(ctx: &mut Ctx<'_, '_, User>, (x, y, flags): (Coord, Coord, Flags)) -> Result<Reply, End> {
    let found = desktop_rect(ctx.dll().desktop.screen).contains(x.0.cast_signed(), y.0.cast_signed());
    answer(ctx, found, flags.0)
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 旗が 0・1・2 でなければ ERROR_INVALID_FLAGS で NULL。他は矩形が [`on_screen`] かと旗から [`answer`]。読めなければ access violation @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Flags)) -> Result<Reply, End>)]
fn monitor_from_rect(ctx: &mut Ctx<'_, '_, User>, (rect, flags): (Va, Flags)) -> Result<Reply, End> {
    if default_of(flags.0).is_none() {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    }
    match ctx.read_or_raise::<Rect>(rect)? {
        Ok(rect) => {
            let found = on_screen(desktop_rect(ctx.dll().desktop.screen), rect);
            answer(ctx, found, flags.0)
        }
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 旗が 0・1・2 でなければ (無い窓でも) ERROR_INVALID_FLAGS で NULL。NULL の窓は旗から [`answer`] (見つからない)。無い窓は ERROR_INVALID_WINDOW_HANDLE で NULL。他は窓の矩形が [`on_screen`] かと旗から [`answer`] @test(the_monitors_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Flags)) -> Result<Reply, End>)]
fn monitor_from_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, flags): (Hwnd, Flags)) -> Result<Reply, End> {
    if default_of(flags.0).is_none() {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    }
    if hwnd.0 == 0 {
        return answer(ctx, false, flags.0);
    }
    let Some(window) = ctx.dll().window(hwnd.0) else {
        return super::imewnd::missing(ctx, hwnd.0, 0);
    };
    let found = on_screen(desktop_rect(ctx.dll().desktop.screen), window.window);
    answer(ctx, found, flags.0)
}

#[cfg(kani)]
mod proofs;
