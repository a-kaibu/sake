//! ウィンドウの追加のバイトの 16 ビットの語 (user32 の `GetWindowWord`・`SetWindowWord`)。
//!
//! Windows 実機 (guest/wininfo.golden・guest/styleword.golden・guest/deskinfo.golden) で測った規則: 位置から 2 バイトが追加のバイトに収まれば読み書きし、最後のエラーは変えない。
//! GWL_USERDATA は利用者の値の下の語。GWL_STYLE は SetWindowWord だけが様式の下の語を替え、手続きへは何も送らない (GetWindowWord は
//! 外の位置)。デスクトップの 0 以上の位置は、読めば 0 でエラーを変えず、書けば ERROR_ACCESS_DENIED。
//! 他の外の位置と負の番号は ERROR_INVALID_INDEX、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, unsupported};
use sake::win::args::{Index, Number};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use crate::User;

use super::longs::{GWL_STYLE, GWL_USERDATA};
use super::{desktop, Hwnd, Role};
use sake_user32_core::longs::Halves;

#[cfg(kani)]
mod proofs;

/// 語の関数。
pub static APIS: [Api; 2] = [
    row!(User32, "GetWindowWord", get_window_word),
    row!(User32, "SetWindowWord", set_window_word),
];

/// 32 ビットの値 `word` の下の語と、`value` があればそれに下の語を替えた値。
///
/// # 契約
/// - 後: 前の下の語と、上の語を残した新しい値 (`value` が無ければ `word` のまま) @kani(user_low_word_exchange)
fn low_exchanged(word: u32, value: Option<u16>) -> (u32, u32) {
    let old = word & 0xFFFF;
    (old, word & 0xFFFF_0000 | value.map(u32::from).absent(Absent::Omitted, old))
}

/// 追加のバイト `extra` の `offset` からの `N` バイト。
///
/// # 契約
/// - 拒む: `N` バイトが追加のバイトの外なら `None`
/// - 後: その `N` バイトを借りる @kani(user_extra_word_fits)
#[flux_rs::spec(fn(&mut [u8], u32) -> Option<&mut [u8; N]>)]
pub(super) fn piece_at<const N: usize>(extra: &mut [u8], offset: u32) -> Option<&mut [u8; N]> {
    extra.get_mut(usize::try_from(offset).ok()?..)?.first_chunk_mut()
}

/// 追加のバイト `extra` の `offset` からの語を読み、`value` があれば書き換える。
///
/// # 契約
/// - 拒む: 2 バイトが追加のバイトの外なら `None`
/// - 後: 前の語。`value` があればその 2 バイトだけが替わる @kani(user_extra_word_exchange)
#[flux_rs::spec(fn(&mut [u8], u32, Option<u16>) -> Option<u32>)]
pub(super) fn exchanged(extra: &mut [u8], offset: u32, value: Option<u16>) -> Option<u32> {
    let word = piece_at(extra, offset)?;
    let old = u16::from_le_bytes(*word);
    if let Some(value) = value {
        *word = value.to_le_bytes();
    }
    Some(u32::from(old))
}

/// `hwnd` の追加のバイトの `index` からの語を読み、`value` があれば書き換える。
///
/// # 契約
/// - 拒む: システムのコントロールの追加のバイト (Windows の内部の欄) と様式の下の語の書き換え、デスクトップの負の番号なら `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 前の語 (GWL_USERDATA は利用者の値の、書き換える GWL_STYLE は様式の下の語)。デスクトップは 0 で、書き換えは ERROR_ACCESS_DENIED。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、追加のバイトの外は ERROR_INVALID_INDEX で 0 @test(sake::guests wininfo::the_default_host_matches_windows) @test(sake::guests styleword::the_default_host_matches_windows) @test(sake::guests deskinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hwnd, Index), Option<u16>) -> Result<Reply, End>)]
fn exchange(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, index): (Hwnd, Index), value: Option<u16>) -> Result<Reply, End> {
    if hwnd.0 == desktop::DESKTOP {
        return match (index.0.cast_signed() < 0, value) {
            (true, _) => Err(unsupported(api, User32Case::UnmeasuredDesktopLong)),
            (false, None) => Ok(Reply::Return(0)),
            (false, Some(_)) => ctx.fail(WinError::ACCESS_DENIED, 0),
        };
    }
    if let Err(reply) = super::api::window_or_fail(ctx, hwnd.0, 0)? {
        return Ok(reply);
    }
    let control = matches!(ctx.dll().roles.of(hwnd), Role::Control(_));
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("ウィンドウが無い"))?;
    if index.0 == GWL_USERDATA {
        // 語の関数は下の 32 ビットの下の語を替え、上の 32 ビットは残す。
        let held = Halves::of(ctx.dll().words.user_data(hwnd));
        let (old, low) = low_exchanged(held.low, value);
        ctx.dll_mut().words.set_user_data(hwnd, Halves { low, ..held }.whole());
        return Ok(Reply::Return(old));
    }
    if index.0 == GWL_STYLE && value.is_some() {
        if control {
            return Err(unsupported(api, User32Case::ControlStyleWord));
        }
        let (old, new) = low_exchanged(window.style, value);
        window.style = new;
        return Ok(Reply::Return(old));
    }
    if control {
        return Err(unsupported(api, User32Case::ControlExtraBytes));
    }
    match exchanged(ctx.dll_mut().words.extra_mut(hwnd), index.0, value) {
        Some(old) => Ok(Reply::Return(old)),
        None => ctx.fail(WinError::INVALID_INDEX, 0),
    }
}

/// # 契約
/// - 拒む: [`exchange`] の拒むもの
/// - 後: 追加のバイトの語 ([`exchange`]) @test(sake::guests wininfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index)) -> Result<Reply, End>)]
fn get_window_word(ctx: &mut Ctx<'_, '_, User>, at: (Hwnd, Index)) -> Result<Reply, End> {
    exchange(ctx, "GetWindowWord", at, None)
}

/// # 契約
/// - 拒む: [`exchange`] の拒むもの
/// - 後: 追加のバイトの語を `value` の下の 16 ビットに替え、前の語を返す ([`exchange`]) @test(sake::guests wininfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index, Number)) -> Result<Reply, End>)]
fn set_window_word(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (Hwnd, Index, Number)) -> Result<Reply, End> {
    let [low, high, ..] = value.0.to_le_bytes();
    exchange(ctx, "SetWindowWord", (hwnd, index), Some(u16::from_le_bytes([low, high])))
}
