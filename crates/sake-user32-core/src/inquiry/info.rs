//! ウィンドウの欄をまとめて読む (user32 の `GetWindowInfo`) と、本当のクラスの名前 (`RealGetWindowClassA`・`RealGetWindowClassW`)。
//!
//! Windows 実機 (guest/wininfo.golden・guest/infostyle.golden) で測った規則:
//! - GetWindowInfo は cbSize の欄を書かずに残りの 56 バイトを全て書いて TRUE。cbSize が 60 でなくても書き、最後のエラーだけを
//!   ERROR_INVALID_PARAMETER にする。無いウィンドウは何も書かずに ERROR_INVALID_WINDOW_HANDLE で FALSE。
//! - 枠の幅は様式と拡張の様式だけで決まる (`borders`)。縁 (WS_EX_CLIENTEDGE) は含まない。
//! - dwExStyle は、WS_VISIBLE のウィンドウなら GetWindowLongA の値に 0x800 を、子でなければさらに 0x20000000 を足したもの。
//! - wCreatorVersion は、実行ファイルのサブシステムの版に関わらず 0x0500 (版 4.0 の実行ファイルでも同じ)。
//! - デスクトップは画面の全体の長方形、枠の幅 0、クラス #32769 (アトム 0x8001) (guest/deskinfo.golden)。
//! - RealGetWindowClass は終わりの 0 を含めて入れ物に収まるだけを写し、写した文字の数を返す。大きさが 0 と 1 なら
//!   ERROR_INSUFFICIENT_BUFFER で 0 で、A 版は大きさが 1 なら終わりの 0 を書き、W 版は書かない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::Rect;
use sake_num::{Absent, OrAbsent as _, host_len, len32};
use sake_winapi::args::{DataLength, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::TRUE;

use super::{View, broken, is_desktop, refused};
use crate::cases::User32Case;
use crate::control::style::WS_EX_STATICEDGE;
use crate::desktop_window::{DESKTOP_ATOM, DESKTOP_CLASS, DESKTOP_INFO_EX_STYLE, DESKTOP_STYLE};
use crate::dialog::window::WS_EX_DLGMODALFRAME;
use crate::monitors::screen_rect;
use crate::restyle::WS_EX_WINDOWEDGE;
use crate::stray::missing;
use crate::styles::{WS_CAPTION, WS_THICKFRAME};
use crate::window::Family;
use sake_kernel32_core::codepage;
use sake_kernel32_core::encoding::Encoding;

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

/// 版 6.0 からの枠の太さ (`padded`) かどうかでの GetWindowInfo の枠の幅 (cxWindowBorders と cyWindowBorders)。
///
/// # 契約
/// - 後: 盛り上がる縁 (WS_EX_WINDOWEDGE) は 2、無くて WS_EX_STATICEDGE なら 1。WS_BORDER か WS_DLGFRAME か WS_EX_DLGMODALFRAME なら 1、太い枠か、`padded` の題名の欄なら 5 を足す @kani(user_info_borders) @test(sake::guests infostyle400::the_default_host_matches_windows) @test(sake::guests infostyle::the_default_host_matches_windows)
const fn borders(padded: bool, style: u32, ex_style: u32) -> u32 {
    let edge = if ex_style & WS_EX_WINDOWEDGE != 0 {
        2u32
    } else if ex_style & WS_EX_STATICEDGE != 0 {
        1
    } else {
        0
    };
    let line = if style & WS_CAPTION != 0 || ex_style & WS_EX_DLGMODALFRAME != 0 { 1 } else { 0 };
    let thick = if style & WS_THICKFRAME != 0 || padded && style & WS_CAPTION == WS_CAPTION { 5 } else { 0 };
    edge.saturating_add(line).saturating_add(thick)
}

/// 長方形 `rect` の四つの語。
///
/// # 契約
/// - 後: 左・上・右・下 @test(sake::guests wininfo::the_default_host_matches_windows)
const fn words(rect: Rect<i32>) -> [u32; 4] {
    [rect.left.cast_unsigned(), rect.top.cast_unsigned(), rect.right.cast_unsigned(), rect.bottom.cast_unsigned()]
}

/// WINDOWINFO の cbSize の後ろの 56 バイト: ウィンドウとクライアントの長方形、様式と拡張の様式、活性の印と枠の幅、クラスのアトム。
///
/// # 契約
/// - 後: 欄を並べ、終わりに版 ([`CREATOR_VERSION`]) を足す @test(sake::guests wininfo::the_default_host_matches_windows) @test(sake::guests deskinfo::the_default_host_matches_windows)
fn fields((window, client): (Rect<i32>, Rect<i32>), (style, ex_style): (u32, u32), (status, border): (u32, u32), atom: u32) -> Vec<u8> {
    let ([a, b, c, d], [e, f, g, h]) = (words(window), words(client));
    [a, b, c, d, e, f, g, h, style, ex_style, status, border, border, atom | CREATOR_VERSION].iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// `GetWindowInfo`。
///
/// # Errors
///
/// 開く一覧と IME のウィンドウ、版 4.0 より古い実行ファイルは扱わない。
///
/// # 契約
/// - 後: cbSize の後ろの 56 バイトを書いて TRUE。cbSize が 60 でなければ最後のエラーを ERROR_INVALID_PARAMETER にする。無いウィンドウは何も書かずに ERROR_INVALID_WINDOW_HANDLE で FALSE。読み書きできなければ access violation @test(window_info_fills_the_fields) @test(sake::guests wininfo::the_default_host_matches_windows) @test(sake::guests infostyle::the_default_host_matches_windows)
pub fn get_window_info(mut view: View<'_>, (hwnd, info): (Hwnd, Va)) -> Result<Answer, Halt> {
    let fields = if is_desktop(hwnd) {
        let screen = screen_rect(view.screen);
        fields((screen, screen), (DESKTOP_STYLE, DESKTOP_INFO_EX_STYLE), (0, 0), DESKTOP_ATOM)
    } else {
        let padded = view.padded.map_err(refused)?;
        let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, 0) };
        let shown = match (window.visible(), window.family) {
            (false, _) => 0,
            (true, Family::Child { .. }) => SHOWN,
            (true, Family::Top | Family::Owned { .. }) => SHOWN | COMPOSED,
        };
        let (rects, atom) = ((window.window, window.client()), u32::from(window.atom));
        let (styles, border) = ((window.style, window.ex_style | shown), borders(padded, window.style, window.ex_style));
        let status = if view.facts.active() == Some(hwnd) { ACTIVE_CAPTION } else { 0 };
        fields(rects, styles, (status, border), atom)
    };
    let [size] = view.guest.words::<1>(info)?;
    view.guest.write(info.wrapping_add(4), &fields)?;
    Ok(if size == INFO_SIZE { Answer::new(TRUE) } else { Answer::fail(WinError::INVALID_PARAMETER, TRUE) })
}

/// `hwnd` の本当のクラスの登録した綴りの名前。無いウィンドウは `None`。
///
/// # 契約
/// - 拒む: W で登録したクラスなら拒む
/// - 後: クラスの名前 (デスクトップは #32769) @test(real_class_names_are_cut_to_the_buffer) @test(sake::guests wininfo::the_default_host_matches_windows)
fn real_name(view: &View<'_>, hwnd: Hwnd) -> Result<Option<Vec<u8>>, Halt> {
    if is_desktop(hwnd) {
        return Ok(Some(DESKTOP_CLASS.to_vec()));
    }
    let Some(window) = view.windows.get(&hwnd) else { return Ok(None) };
    let (name, encoding) = view.facts.class(window.atom).ok_or(broken("ウィンドウのクラスが無い"))?;
    if encoding == Encoding::Wide {
        return Err(refused(User32Case::WideClassName));
    }
    Ok(Some(name.to_vec()))
}

/// 大きさ `size` の入れ物に、終わりの 0 を残して入る `name` の前の部分。
///
/// # 契約
/// - 拒む: 大きさが 0 か 1 なら `None`
/// - 後: 長さが `size - 1` 以下の、一番長い前の部分 @kani(user_real_class_fits)
fn fitted<T>(name: &[T], size: u32) -> Option<&[T]> {
    let room = host_len(size.checked_sub(1)?);
    if room == 0 {
        return None;
    }
    Some(name.get(..room).absent(Absent::PastEnd, name))
}

/// `RealGetWindowClassA`。
///
/// # Errors
///
/// W で登録したクラス、開く一覧と IME のウィンドウは扱わない。
///
/// # 契約
/// - 後: 本当のクラスの名前を大きさ -1 バイトまで終わりの 0 と一緒に書き、書いた長さを返す。大きさが 0 なら何も書かず、1 なら 0 だけを書いて ERROR_INSUFFICIENT_BUFFER で 0。書けなければ access violation @test(real_class_names_are_cut_to_the_buffer) @test(sake::guests wininfo::the_default_host_matches_windows)
pub fn real_get_window_class_a(mut view: View<'_>, (hwnd, buffer, size): (Hwnd, Va, DataLength)) -> Result<Answer, Halt> {
    let Some(name) = real_name(&view, hwnd)? else { return missing(&view.strays, hwnd, 0) };
    let fit = fitted(&name, size.0);
    let mut bytes = fit.absent_default(Absent::Unset).to_vec();
    let count = len32(bytes.len()).ok_or(broken("写す長さ"))?;
    bytes.push(0);
    if size.0 != 0 {
        view.guest.write(buffer, &bytes)?;
    }
    Ok(if fit.is_some() { Answer::new(count) } else { Answer::fail(WinError::INSUFFICIENT_BUFFER, 0) })
}

/// `RealGetWindowClassW`。
///
/// # Errors
///
/// W で登録したクラス、開く一覧と IME のウィンドウは扱わない。
///
/// # 契約
/// - 後: 本当のクラスの名前を大きさ -1 単位まで終わりの 0 と一緒に書き、書いた長さを返す。大きさが 0 か 1 なら何も書かずに ERROR_INSUFFICIENT_BUFFER で 0。書けなければ access violation @test(real_class_names_are_cut_to_the_buffer) @test(sake::guests wininfo::the_default_host_matches_windows)
pub fn real_get_window_class_w(mut view: View<'_>, (hwnd, buffer, size): (Hwnd, Va, DataLength)) -> Result<Answer, Halt> {
    let Some(name) = real_name(&view, hwnd)? else { return missing(&view.strays, hwnd, 0) };
    let name = codepage::wide(&name, view.code_page).ok_or(broken("クラスの名前"))?;
    let Some(fit) = fitted(&name, size.0) else {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    };
    let count = len32(fit.len()).ok_or(broken("写す長さ"))?;
    let mut units = fit.to_vec();
    units.push(0);
    let bytes: Vec<u8> = units.iter().flat_map(|unit: &u16| unit.to_le_bytes()).collect();
    view.guest.write(buffer, &bytes)?;
    Ok(Answer::new(count))
}
