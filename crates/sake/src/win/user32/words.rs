//! ウィンドウの追加のバイトの 16 ビットの語 (user32 の `GetWindowWord`・`SetWindowWord`)。
//!
//! Windows 実機 (guest/wininfo.golden) で測った規則: 位置から 2 バイトが追加のバイトに収まれば読み書きし、最後のエラーは変えない。
//! GWL_USERDATA は利用者の値の下の語。他の外の位置と負の番号は ERROR_INVALID_INDEX、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::state;
use crate::win::user32::User;

use super::api::GWL_USERDATA;
use super::{Hwnd, Role};

#[cfg(kani)]
mod proofs;

/// 語の関数。
pub static APIS: [Api; 2] = [
    api!(User32, "GetWindowWord", get_window_word),
    api!(User32, "SetWindowWord", set_window_word),
];

/// 32 ビットの値 `word` の下の語と、`value` があればそれに下の語を替えた値。
///
/// # 契約
/// - 後: 前の下の語と、上の語を残した新しい値 (`value` が無ければ `word` のまま) @kani(user_low_word_exchange)
///
/// 篩型で絞らない: 値はどの値でも (バイトを入れ替えるだけ)
#[flux_rs::spec(fn(u32, Option<u16>) -> (u32, u32))]
fn low_exchanged(word: u32, value: Option<u16>) -> (u32, u32) {
    let old = word & 0xFFFF;
    (old, word & 0xFFFF_0000 | value.map_or(old, u32::from))
}

/// 追加のバイト `extra` の `offset` からの 2 バイト。
///
/// # 契約
/// - 拒む: 2 バイトが追加のバイトの外なら `None`
/// - 後: その 2 バイト @kani(user_extra_word_fits)
///
/// 篩型で絞らない: 位置はどの値でも (範囲の外は `None`)
#[flux_rs::spec(fn(&mut [u8], u32) -> Option<&mut [u8; 2]>)]
fn word_at(extra: &mut [u8], offset: u32) -> Option<&mut [u8; 2]> {
    extra.get_mut(usize::try_from(offset).ok()?..)?.first_chunk_mut()
}

/// `hwnd` の追加のバイトの `index` からの語を読み、`value` があれば書き換える。
///
/// # 契約
/// - 拒む: システムのコントロールの追加のバイト (Windows の内部の欄) なら `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 前の語 (GWL_USERDATA は利用者の値の下の語)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、追加のバイトの外は ERROR_INVALID_INDEX で 0 @test(sake::guests wininfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, u32), Option<u16>) -> Result<Reply, End>)]
fn exchange(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, index): (u32, u32), value: Option<u16>) -> Result<Reply, End> {
    if let Err(reply) = super::api::window_or_fail(ctx, hwnd, 0)? {
        return Ok(reply);
    }
    let window = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)).ok_or(state("ウィンドウが無い"))?;
    if index == GWL_USERDATA {
        let (old, new) = low_exchanged(window.user_data, value);
        window.user_data = new;
        return Ok(Reply::Return(old));
    }
    if matches!(window.role, Role::Control(_)) {
        return Err(unsupported(api, User32Case::ControlExtraBytes));
    }
    let Some(word) = word_at(&mut window.extra, index) else {
        return ctx.fail(WinError::INVALID_INDEX, 0);
    };
    let old = u16::from_le_bytes(*word);
    if let Some(value) = value {
        *word = value.to_le_bytes();
    }
    Ok(Reply::Return(u32::from(old)))
}

/// # 契約
/// - 拒む: [`exchange`] の拒むもの
/// - 後: 追加のバイトの語 ([`exchange`]) @test(sake::guests wininfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_word(ctx: &mut Ctx<'_, '_, User>, at: (u32, u32)) -> Result<Reply, End> {
    exchange(ctx, "GetWindowWord", at, None)
}

/// # 契約
/// - 拒む: [`exchange`] の拒むもの
/// - 後: 追加のバイトの語を `value` の下の 16 ビットに替え、前の語を返す ([`exchange`]) @test(sake::guests wininfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_window_word(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (u32, u32, u32)) -> Result<Reply, End> {
    let [low, high, ..] = value.to_le_bytes();
    exchange(ctx, "SetWindowWord", (hwnd, index), Some(u16::from_le_bytes([low, high])))
}
