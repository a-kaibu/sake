//! ウィンドウの題名を読む関数 (user32 の `GetWindowTextA`・`GetWindowTextLengthA`) と、DefWindowProcA の
//! WM_GETTEXT・WM_GETTEXTLENGTH の既定の処理 (guest/wintext.golden)。
//!
//! 自分のスレッドのウィンドウへは WM_GETTEXT・WM_GETTEXTLENGTH を送り、手続きの答えを返す。既定の処理は
//! 覚えている題名を写す。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use super::Hwnd;
use super::api::{send, window_or_fail};
use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::callback::{Arg, Then};
use crate::win::Reply;

/// 題名を読む関数。
pub static APIS: [Api; 2] = [
    api!(User32, "GetWindowTextA", get_window_text_a),
    api!(User32, "GetWindowTextLengthA", get_window_text_length_a),
];

/// WM_GETTEXT。
pub(super) const WM_GETTEXT: u32 = 0x000D;
/// WM_GETTEXTLENGTH。
pub(super) const WM_GETTEXTLENGTH: u32 = 0x000E;

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、0 でない大きさで NULL の入れ物なら `Unsupported`
/// - 後: 大きさが 0 でなければ先に入れ物の先頭を 0 にする (書けなければアクセス違反)。大きさが 0 なら送らずに 0。他は (負でも) WM_GETTEXT (大きさ、入れ物) を送り、手続きの答えを返す。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests wintext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物の先頭か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_window_text_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, buffer, size): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    // 大きさが 0 でなければ、ウィンドウを確かめる前に入れ物の先頭を 0 にする (guest/wintext.golden の silent・gone)。
    if size != 0 {
        if buffer == 0 {
            return Err(unsupported("GetWindowTextA", User32Case::NullBuffer));
        }
        if let Err(reply) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &[0]).or_raise(at)? {
            return Ok(reply);
        }
    }
    let window = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return Err(unsupported("GetWindowTextA", User32Case::OtherThreadsWindow));
    }
    // 大きさ 0 は送らずに 0 (guest/wintext.golden の own.zero)。
    if size == 0 {
        return Ok(Reply::Return(0));
    }
    send(ctx, Hwnd(hwnd), WM_GETTEXT, Arg::Value(size), Arg::Value(buffer), Then::Result)
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウなら `Unsupported`
/// - 後: WM_GETTEXTLENGTH を送り、手続きの答えを返す。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests wintext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_window_text_length_a(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    let window = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return Err(unsupported("GetWindowTextLengthA", User32Case::OtherThreadsWindow));
    }
    send(ctx, Hwnd(hwnd), WM_GETTEXTLENGTH, Arg::Value(0), Arg::Value(0), Then::Result)
}

/// DefWindowProcA の WM_GETTEXT: 題名を `size` - 1 バイトまで写して終わりの 0 を書き、写したバイトの数を返す。
///
/// # 契約
/// - 拒む: 2 バイト文字を含む題名を切り詰めるなら `Unsupported`
/// - 後: `size` が 0 なら何も書かずに 0、負なら先頭に 0 だけを書いて 0。そうでなければ題名の先頭の min(長さ, `size` - 1) バイトと 0 を書き、その数。書けなければアクセス違反 @test(sake::guests wintext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn default_get_text(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, size: u32, buffer: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let Some(text) = ctx.dll().window(handle.0).map(|window| window.text.clone()) else {
        return Ok(Reply::Return(0));
    };
    // 負の大きさは先頭に終わりの 0 だけを書いて 0 (guest/wintext.golden の direct.negative)。
    if size.cast_signed() < 0 {
        return match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &[0]).or_raise(at)? {
            Ok(()) => Ok(Reply::Return(0)),
            Err(reply) => Ok(reply),
        };
    }
    let Some(room) = usize::try_from(size).ok().and_then(|size| size.checked_sub(1)) else {
        return Ok(Reply::Return(0));
    };
    let count = text.len().min(room);
    if count < text.len() && text.iter().any(|&byte| byte >= 0x80) {
        return Err(unsupported("DefWindowProcA", User32Case::TruncateDoubleByteTitle));
    }
    let mut copied = text.get(..count).map_or_default(<[u8]>::to_vec);
    copied.push(0);
    if let Err(reply) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &copied).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(u32::try_from(count).unwrap_or(u32::MAX)))
}

/// DefWindowProcA の WM_GETTEXTLENGTH: 題名のバイトの数。
///
/// # 契約
/// - 後: 題名のバイトの数 (無いウィンドウは 0) @test(sake::guests wintext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> u32)]
pub(super) fn default_text_length(ctx: &Ctx<'_, '_, User>, handle: Hwnd) -> u32 {
    ctx.dll().window(handle.0).map_or(0, |window| u32::try_from(window.text.len()).unwrap_or(u32::MAX))
}
