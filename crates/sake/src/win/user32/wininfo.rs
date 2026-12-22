//! ウィンドウの欄をまとめて読む (user32 の `GetWindowInfo`) と、本当のクラスの名前 (`RealGetWindowClassA`・`RealGetWindowClassW`)。
//!
//! Windows 実機 (guest/wininfo.golden・guest/infostyle.golden) で測った規則:
//! - GetWindowInfo は cbSize の欄を書かずに残りの 56 バイトを全て書いて TRUE。cbSize が 60 でなくても書き、最後のエラーだけを
//!   ERROR_INVALID_PARAMETER にする。無いウィンドウは何も書かずに ERROR_INVALID_WINDOW_HANDLE で FALSE。
//! - 枠の幅は様式と拡張の様式だけで決まる ([`borders`])。縁 (WS_EX_CLIENTEDGE) は含まない。
//! - dwExStyle は、WS_VISIBLE のウィンドウなら GetWindowLongA の値に 0x800 を、子でなければさらに 0x20000000 を足したもの。
//! - wCreatorVersion は、実行ファイルのサブシステムの版に関わらず 0x0500 (版 4.0 の実行ファイルでも同じ)。
//! - デスクトップは画面の全体の長方形、枠の幅 0、クラス #32769 (アトム 0x8001) (guest/deskinfo.golden)。
//! - RealGetWindowClass は終わりの 0 を含めて入れ物に収まるだけを写し、写した文字の数を返す。大きさが 0 と 1 なら
//!   ERROR_INSUFFICIENT_BUFFER で 0 で、A 版は大きさが 1 なら終わりの 0 を書き、W 版は書かない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::{Va, host_len, le_bytes, len32};
use crate::run::CodePage;
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::{Reply, state};

use super::control::WS_EX_STATICEDGE;
use super::dialog::WS_EX_DLGMODALFRAME;
use super::frame::{FrameEra, WS_CAPTION, WS_EX_WINDOWEDGE, WS_THICKFRAME};
use super::{desktop, Encoding, Family, Hwnd, Rect};

/// 欄の関数。
pub static APIS: [Api; 3] = [
    api!(User32, "GetWindowInfo", get_window_info),
    api!(User32, "RealGetWindowClassA", real_get_window_class_a),
    api!(User32, "RealGetWindowClassW", real_get_window_class_w),
];

/// WINDOWINFO の cbSize。
const INFO_SIZE: u32 = 60;
/// WS_VISIBLE のウィンドウの dwExStyle に足す印。
const SHOWN: u32 = 0x0800;
/// 見える、子でないウィンドウ (デスクトップの合成が描くもの) の dwExStyle に足す印。
const COMPOSED: u32 = 0x2000_0000;
/// wCreatorVersion の欄 (上位の 16 ビット)。
const CREATOR_VERSION: u32 = 0x0500_0000;
/// WS_ACTIVECAPTION。
const ACTIVE_CAPTION: u32 = 1;

/// 枠の太さの決まり方 `era` での GetWindowInfo の枠の幅 (cxWindowBorders と cyWindowBorders)。
///
/// # 契約
/// - 後: 盛り上がる縁 (WS_EX_WINDOWEDGE) は 2、無くて WS_EX_STATICEDGE なら 1。WS_BORDER か WS_DLGFRAME か WS_EX_DLGMODALFRAME なら 1、太い枠か、版 6.0 からの (`era` が `Padded` の) 題名の欄なら 5 を足す @kani(user_info_borders) @test(sake::guests infostyle400::the_default_host_matches_windows) @test(sake::guests infostyle::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(FrameEra, u32, u32) -> u32)]
const fn borders(era: FrameEra, style: u32, ex_style: u32) -> u32 {
    let edge = if ex_style & WS_EX_WINDOWEDGE != 0 {
        2u32
    } else if ex_style & WS_EX_STATICEDGE != 0 {
        1
    } else {
        0
    };
    let line = if style & WS_CAPTION != 0 || ex_style & WS_EX_DLGMODALFRAME != 0 { 1 } else { 0 };
    let thick = if style & WS_THICKFRAME != 0 || matches!(era, FrameEra::Padded) && style & WS_CAPTION == WS_CAPTION { 5 } else { 0 };
    edge.saturating_add(line).saturating_add(thick)
}

/// 長方形 `rect` の四つの語。
///
/// # 契約
/// - 後: 左・上・右・下 @test(sake::guests wininfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも (写すだけ)
#[flux_rs::spec(fn(Rect) -> [u32; 4])]
const fn words(rect: Rect) -> [u32; 4] {
    [rect.left.cast_unsigned(), rect.top.cast_unsigned(), rect.right.cast_unsigned(), rect.bottom.cast_unsigned()]
}

/// WINDOWINFO の cbSize の後ろの 56 バイト: ウィンドウとクライアントの長方形、様式と拡張の様式、活性の印と枠の幅、クラスのアトム。
///
/// # 契約
/// - 後: 欄を並べ、終わりに版 ([`CREATOR_VERSION`]) を足す @test(sake::guests wininfo::the_default_host_matches_windows) @test(sake::guests deskinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (並べるだけ)
#[flux_rs::spec(fn((Rect, Rect), (u32, u32), (u32, u32), u32) -> Vec<u8>)]
fn fields((window, client): (Rect, Rect), (style, ex_style): (u32, u32), (status, border): (u32, u32), atom: u32) -> Vec<u8> {
    let ([a, b, c, d], [e, f, g, h]) = (words(window), words(client));
    le_bytes(&[a, b, c, d, e, f, g, h, style, ex_style, status, border, border, atom | CREATOR_VERSION])
}

/// # 契約
/// - 拒む: kome の失敗か、最後のエラーを書けなければ `End`
/// - 後: cbSize の後ろの 56 バイトを書いて TRUE。cbSize が 60 でなければ最後のエラーを ERROR_INVALID_PARAMETER にする。無いウィンドウは何も書かずに ERROR_INVALID_WINDOW_HANDLE で FALSE。読み書きできなければ access violation @test(sake::guests wininfo::the_default_host_matches_windows) @test(sake::guests infostyle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_info(ctx: &mut Ctx<'_, '_, User>, (hwnd, info): (u32, u32)) -> Result<Reply, End> {
    let fields = if hwnd == desktop::DESKTOP {
        let screen = desktop::desktop_rect(ctx.dll().desktop.screen);
        fields((screen, screen), (desktop::DESKTOP_STYLE, desktop::DESKTOP_INFO_EX_STYLE), (0, 0), desktop::DESKTOP_ATOM)
    } else {
        let era = super::frame::era("GetWindowInfo", ctx.core())?;
        let window = match super::api::window_or_fail(ctx, hwnd, 0)? {
            Ok(window) => window,
            Err(reply) => return Ok(reply),
        };
        let shown = match (window.visible, window.family) {
            (false, _) => 0,
            (true, Family::Child { .. }) => SHOWN,
            (true, Family::Top | Family::Owned { .. }) => SHOWN | COMPOSED,
        };
        let (rects, atom) = ((window.window, window.client), u32::from(window.atom));
        let (styles, border) = ((window.style, window.ex_style | shown), borders(era, window.style, window.ex_style));
        let status = if ctx.dll().desktop.activation.active() == Some(Hwnd(hwnd)) { ACTIVE_CAPTION } else { 0 };
        fields(rects, styles, (status, border), atom)
    };
    let size = match ctx.read_or_raise::<u32>(Va::new(info))? {
        Ok(size) => size,
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = ctx.write_or_raise(Va::new(info).wrapping_add(4), &fields)? {
        return Ok(reply);
    }
    if size == INFO_SIZE { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::INVALID_PARAMETER, TRUE) }
}

/// `hwnd` の本当のクラスの登録した綴りの名前。
///
/// # 契約
/// - 拒む: W で登録したクラスなら `api` の `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: クラスの名前 (デスクトップは #32769)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 を返す答え @test(sake::guests wininfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
fn class_name(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    if hwnd == desktop::DESKTOP {
        return Ok(Ok(desktop::DESKTOP_CLASS.to_vec()));
    }
    let atom = match super::api::window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window.atom,
        Err(reply) => return Ok(Err(reply)),
    };
    let class = ctx.dll().local.classes.get(&atom).ok_or(state("ウィンドウのクラスが無い"))?;
    if class.encoding == Encoding::Wide {
        return Err(unsupported(api, User32Case::WideClassName));
    }
    Ok(Ok(class.name.clone()))
}

/// 大きさ `size` の入れ物に、終わりの 0 を残して入る `name` の前の部分。
///
/// # 契約
/// - 拒む: 大きさが 0 か 1 なら `None`
/// - 後: 長さが `size - 1` 以下の、一番長い前の部分 @kani(user_real_class_fits)
///
/// 篩型で絞らない: 大きさはどの値でも (狭めるだけ)
#[flux_rs::spec(fn(&[T], u32) -> Option<&[T]>)]
fn fitted<T>(name: &[T], size: u32) -> Option<&[T]> {
    let room = host_len(size.checked_sub(1)?);
    if room == 0 {
        return None;
    }
    Some(name.get(..room).unwrap_or(name))
}

/// # 契約
/// - 拒む: [`class_name`] の拒むもの
/// - 後: 本当のクラスの名前を大きさ -1 バイトまで終わりの 0 と一緒に書き、書いた長さを返す。大きさが 0 なら何も書かず、1 なら 0 だけを書いて ERROR_INSUFFICIENT_BUFFER で 0。書けなければ access violation @test(sake::guests wininfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn real_get_window_class_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, buffer, size): (u32, u32, u32)) -> Result<Reply, End> {
    let name = match class_name(ctx, "RealGetWindowClassA", hwnd)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let fit = fitted(&name, size);
    let mut bytes = fit.unwrap_or_default().to_vec();
    let count = len32(bytes.len()).ok_or(state("写す長さ"))?;
    bytes.push(0);
    if size != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(buffer), &bytes)?
    {
        return Ok(reply);
    }
    if fit.is_some() { Ok(Reply::Return(count)) } else { ctx.fail(WinError::INSUFFICIENT_BUFFER, 0) }
}

/// # 契約
/// - 拒む: [`class_name`] の拒むもの。コードページで読めない名前なら内部の不変条件の違反
/// - 後: 本当のクラスの名前を大きさ -1 単位まで終わりの 0 と一緒に書き、書いた長さを返す。大きさが 0 か 1 なら何も書かずに ERROR_INSUFFICIENT_BUFFER で 0。書けなければ access violation @test(sake::guests wininfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn real_get_window_class_w(ctx: &mut Ctx<'_, '_, User>, (hwnd, buffer, size): (u32, u32, u32)) -> Result<Reply, End> {
    let name = match class_name(ctx, "RealGetWindowClassW", hwnd)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let code_page: CodePage = ctx.core().code_page;
    let name = crate::win::kernel32::codepage::wide(&name, code_page).ok_or(state("クラスの名前"))?;
    let Some(fit) = fitted(&name, size) else {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    };
    let count = len32(fit.len()).ok_or(state("写す長さ"))?;
    let mut units = fit.to_vec();
    units.push(0);
    match ctx.write_or_raise(Va::new(buffer), &le_bytes(&units))? {
        Ok(()) => Ok(Reply::Return(count)),
        Err(reply) => Ok(reply),
    }
}
