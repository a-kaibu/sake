//! user32 の画面 (モニター) の関数: EnumDisplayMonitors・GetMonitorInfoA・W・MonitorFromPoint・MonitorFromRect・
//! MonitorFromWindow。問い合わせの処理と規則は [`sake_user32_core::monitors`]。
//!
//! EnumDisplayMonitors (DC 無し) は画面の矩形と範囲の重なりが空でなければ呼び返しを一度 (画面、NULL、重なり、データ)
//! 呼び、呼び返しの答えをそのまま返す。重なりが空 (逆さの範囲も) なら呼ばずに TRUE。最後のエラーは変えない
//! (Windows 実機 guest/monitors.golden)。

use sake_geom::Point;
use sake::win::args::{Coord, Flags, Hdc, Param};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::guest::Va;
use sake::win::step::Guest;
use sake_user32_core::monitors::{self, View, chosen_for, screen_rect};
use sake_user32_core::stray::Strays;
use super::Rect;
use sake::end::End;
use sake::win::api::{Api, TRUE, unsupported};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::error::WinError;
use sake::win::Reply;

pub use sake_user32_core::monitors::PRIMARY;
pub(super) use sake_user32_core::monitors::{clipped, on_screen};

/// 画面の関数。
pub static APIS: [Api; 6] = [
    row!(User32, "EnumDisplayMonitors", enum_display_monitors, crate::frame::FirstUse::BOTH),
    row!(User32, "GetMonitorInfoA", pure(view) monitors::get_monitor_info_a),
    row!(User32, "GetMonitorInfoW", pure(view) monitors::get_monitor_info_w),
    row!(User32, "MonitorFromPoint", monitor_from_point),
    row!(User32, "MonitorFromRect", pure(view) monitors::monitor_from_rect, crate::frame::FirstUse::SIZED),
    row!(User32, "MonitorFromWindow", pure(view) monitors::monitor_from_window),
];

/// 問い合わせの借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let user: &User = user;
    let screen = user.desktop.screen();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    View { screen, work: super::spi::work_area(screen), windows: &user.windows, strays, guest: Guest::new(env, process) }
}

/// # 契約
/// - 拒む: DC を渡されたら `End` (呼び返しへ渡す DC を測っていない)。kome の失敗なら `End`
/// - 後: 画面と範囲 (NULL なら画面全体) の重なりが空でなければ、呼び返しを (画面、NULL、重なりの RECT、データ) で呼んでその答えを返す。空なら呼ばずに TRUE。最後のエラーは変えない。範囲を読めなければ access violation @test(sake::translated guest::monitors::the_translated_run_matches_windows)
/// - 失敗: 変えうる ctx — 範囲を読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Va, Va, Param)) -> Result<Reply, End>)]
fn enum_display_monitors(ctx: &mut Ctx<'_, '_, User>, (dc, clip, proc, data): (Hdc, Va, Va, Param)) -> Result<Reply, End> {
    const API: &str = "EnumDisplayMonitors";
    if dc.0 != 0 {
        return Err(unsupported(API, User32Case::EnumWithDc));
    }
    let screen = screen_rect(ctx.dll().desktop.screen());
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
/// - 拒む: kome の失敗なら `End`
/// - 後: 旗が 0・1・2 でなければ ERROR_INVALID_FLAGS で NULL。他は点が画面にあるかと旗の答え (最後のエラーは変えない) @test(sake::translated guest::monitors::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Coord, Coord, Flags)) -> Result<Reply, End>)]
fn monitor_from_point(ctx: &mut Ctx<'_, '_, User>, (x, y, flags): (Coord, Coord, Flags)) -> Result<Reply, End> {
    let found = screen_rect(ctx.dll().desktop.screen()).contains(Point { x: x.0, y: y.0 });
    match chosen_for(found, flags.0) {
        Some(monitor) => Ok(Reply::Return(monitor)),
        None => ctx.fail(WinError::INVALID_FLAGS, 0),
    }
}
