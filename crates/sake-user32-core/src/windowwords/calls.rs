//! ウィンドウの追加のバイトの 16 ビットの語 (user32 の `GetWindowWord`・`SetWindowWord`)。
//!
//! Windows 実機 (guest/wininfo.golden・guest/styleword.golden・guest/deskinfo.golden) で測った規則: 位置から 2 バイトが追加のバイトに収まれば読み書きし、最後のエラーは変えない。
//! GWL_USERDATA は利用者の値の下の語。GWL_STYLE は SetWindowWord だけが様式の下の語を替え、手続きへは何も送らない (GetWindowWord は
//! 外の位置)。デスクトップの 0 以上の位置は、読めば 0 でエラーを変えず、書けば ERROR_ACCESS_DENIED。
//! 他の外の位置と負の番号は ERROR_INVALID_INDEX、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Hwnd, Index, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::WindowWords;
use crate::cases::User32Case;
use crate::childpoint::Controls;
use crate::longs::Halves;
use crate::stray::{Strays, missing};
use crate::windows::Windows;

/// GWL_STYLE。
pub const GWL_STYLE: u32 = (-16i32).cast_unsigned();
/// GWL_USERDATA。
pub const GWL_USERDATA: u32 = (-21i32).cast_unsigned();

/// 語の関数の状態。
pub struct View<'a> {
    /// ウィンドウの表。
    pub windows: &'a mut Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// システムのコントロール。
    pub controls: &'a dyn Controls,
    /// デスクトップのウィンドウ。
    pub desktop: Hwnd,
    /// ウィンドウごとの追加のバイトと利用者の値。
    pub words: &'a mut WindowWords,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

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
#[must_use]
#[flux_rs::spec(fn(&mut [u8], u32) -> Option<&mut [u8; N]>)]
pub fn piece_at<const N: usize>(extra: &mut [u8], offset: u32) -> Option<&mut [u8; N]> {
    extra.get_mut(usize::try_from(offset).ok()?..)?.first_chunk_mut()
}

/// 追加のバイト `extra` の `offset` からの語を読み、`value` があれば書き換える。
///
/// # 契約
/// - 拒む: 2 バイトが追加のバイトの外なら `None`
/// - 後: 前の語。`value` があればその 2 バイトだけが替わる @kani(user_extra_word_exchange)
#[must_use]
#[flux_rs::spec(fn(&mut [u8], u32, Option<u16>) -> Option<u32>)]
pub fn exchanged(extra: &mut [u8], offset: u32, value: Option<u16>) -> Option<u32> {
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
/// - 拒む: システムのコントロールの追加のバイト (Windows の内部の欄) と様式の下の語の書き換え、デスクトップの負の番号と、[`missing`] の拒むもの
/// - 後: 前の語 (GWL_USERDATA は利用者の値の、書き換える GWL_STYLE は様式の下の語)。デスクトップは 0 で、書き換えは ERROR_ACCESS_DENIED。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、追加のバイトの外は ERROR_INVALID_INDEX で 0 @test(words_are_exchanged_in_place) @test(sake::guests wininfo::the_default_host_matches_windows) @test(sake::guests styleword::the_default_host_matches_windows) @test(sake::guests deskinfo::the_default_host_matches_windows)
fn exchange(view: View<'_>, (hwnd, index): (Hwnd, Index), value: Option<u16>) -> Result<Answer, Halt> {
    if hwnd == view.desktop {
        return match (index.0.cast_signed() < 0, value) {
            (true, _) => Err(refused(User32Case::UnmeasuredDesktopLong)),
            (false, None) => Ok(Answer::new(0)),
            (false, Some(_)) => Ok(Answer::fail(WinError::ACCESS_DENIED, 0)),
        };
    }
    let Some(window) = view.windows.get_mut(hwnd) else { return missing(&view.strays, hwnd, 0) };
    let control = view.controls.is_control(hwnd);
    if index.0 == GWL_USERDATA {
        // 語の関数は下の 32 ビットの下の語を替え、上の 32 ビットは残す。
        let held = Halves::of(view.words.user_data(hwnd));
        let (old, low) = low_exchanged(held.low, value);
        view.words.set_user_data(hwnd, Halves { low, ..held }.whole());
        return Ok(Answer::new(old));
    }
    if index.0 == GWL_STYLE && value.is_some() {
        if control {
            return Err(refused(User32Case::ControlStyleWord));
        }
        let (old, new) = low_exchanged(window.style, value);
        window.style = new;
        return Ok(Answer::new(old));
    }
    if control {
        return Err(refused(User32Case::ControlExtraBytes));
    }
    Ok(match exchanged(view.words.extra_mut(hwnd), index.0, value) {
        Some(old) => Answer::new(old),
        None => Answer::fail(WinError::INVALID_INDEX, 0),
    })
}

/// `GetWindowWord`。
///
/// # Errors
///
/// [`exchange`] の拒むもの。
///
/// # 契約
/// - 後: 追加のバイトの語 ([`exchange`]) @test(words_are_exchanged_in_place) @test(sake::guests wininfo::the_default_host_matches_windows)
pub fn get_window_word(view: View<'_>, at: (Hwnd, Index)) -> Result<Answer, Halt> {
    exchange(view, at, None)
}

/// `SetWindowWord`。
///
/// # Errors
///
/// [`exchange`] の拒むもの。
///
/// # 契約
/// - 後: 追加のバイトの語を `value` の下の 16 ビットに替え、前の語を返す ([`exchange`]) @test(words_are_exchanged_in_place) @test(sake::guests wininfo::the_default_host_matches_windows)
pub fn set_window_word(view: View<'_>, (hwnd, index, value): (Hwnd, Index, Number)) -> Result<Answer, Halt> {
    let [low, high, ..] = value.0.to_le_bytes();
    exchange(view, (hwnd, index), Some(u16::from_le_bytes([low, high])))
}
