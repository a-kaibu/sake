//! SB_SETPARTS・SB_GETPARTS・SB_GETRECT と、区画の文字。

use sake_num::host_len;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{Bars, Facts, Function, Next, Procedure, Request, ask, done, held, lacking, refused};
use super::super::{LIMIT, extent, grip, measured};
use crate::cases::Comctl32Case;

/// 区画の文字の長さの上限。
const TEXT_LIMIT: usize = 0x7FFF;

fn message() -> Halt {
    refused(Comctl32Case::StatusMessage)
}

/// `words` を書く。
///
/// # 契約
/// - 拒む: 書けない番地
/// - 後: 語を順に書く @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn write<const N: usize>(guest: &mut Guest<'_>, at: u32, words: [u32; N]) -> Result<(), Halt> {
    let bytes = words.map(u32::to_le_bytes).concat();
    guest.write(Va::new(at), &bytes).map_err(|_| message())
}

/// 番地 `text` の UTF-16 の文字 (NULL は空)。
///
/// # 契約
/// - 拒む: 長すぎる文字
/// - 失敗: 読めない番地
/// - 後: 文字 @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn units(guest: &mut Guest<'_>, text: u32) -> Result<Vec<u16>, Halt> {
    if text == 0 {
        return Ok(Vec::new());
    }
    guest.wide_string(Va::new(text), TEXT_LIMIT)?.ok_or_else(message)
}

/// SB_SETPARTS: `count` 個の右の端を読んで区画を替え、TRUE。
///
/// # 契約
/// - 拒む: 状態の無い帯、記録していない数と端
/// - 失敗: 読めない番地
/// - 後: 区画を替えて帯を描き直させ TRUE @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn set(state: &mut Bars<'_>, hwnd: Hwnd, count: u32, list: u32) -> Procedure {
    held(state.bars, hwnd)?;
    if count > LIMIT {
        return Err(message());
    }
    let mut ends = Vec::new();
    let mut at = list;
    for _ in 0..count {
        let [end] = state.guest.words::<1>(Va::new(at))?;
        ends.push(end.cast_signed());
        at = at.wrapping_add(4);
    }
    if !measured(&ends) {
        return Err(message());
    }
    held(state.bars, hwnd)?.set_ends(&ends);
    ask(Request::Call(Function::Invalidate, vec![hwnd.0, 0, 1]), Next::Answered(1))
}

/// SB_GETPARTS: 区画の数を返し、`room` 個までの右の端を `list` に書く。
///
/// # 契約
/// - 拒む: 状態の無い帯、書けない番地
/// - 後: 区画の数 @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn ends(state: &mut Bars<'_>, hwnd: Hwnd, room: u32, list: u32) -> Procedure {
    let ends: Vec<i32> = held(state.bars, hwnd)?.parts.iter().map(|part| part.end).collect();
    let mut at = list;
    for &end in ends.iter().take(host_len(room)) {
        write(&mut state.guest, at, [end.cast_unsigned()])?;
        at = at.wrapping_add(4);
    }
    done(u32::try_from(ends.len()).map_err(|_| message())?)
}

/// SB_GETRECT: `index` 番目の区画の長方形を `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 状態の無い帯か親の無い帯、測っていない区画の形、書けない番地
/// - 後: 区画があれば長方形を書いて TRUE、無ければ何も書かず FALSE @test(sake::guests statuspaint::the_default_host_matches_windows) @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn rectangle(state: &mut Bars<'_>, hwnd: Hwnd, (index, out): (u32, u32), facts: Option<Facts>) -> Procedure {
    let facts = facts.ok_or_else(message)?;
    let parent = facts.parent.ok_or_else(message)?;
    let bar = held(state.bars, hwnd).map_err(|_| lacking())?;
    let width = grip(parent.style, bar.version6).ok_or_else(message)?;
    let rects = bar.rects(extent(facts.client), width).ok_or_else(message)?;
    let Some(&found) = rects.get(host_len(index)) else {
        return done(0);
    };
    write(&mut state.guest, out, [found.left, found.top, found.right, found.bottom].map(i32::cast_unsigned))?;
    done(1)
}

/// SB_SETTEXTW: `index` 番目の区画の文字を番地 `text` の文字にする。NULL は空の文字。
///
/// # 契約
/// - 拒む: 描き方の旗 (下の 8 ビットの上)、状態の無い帯、長すぎる文字
/// - 失敗: 読めない番地
/// - 後: 区画があれば文字を替えて TRUE、無ければ FALSE @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn set_text(state: &mut Bars<'_>, hwnd: Hwnd, index: u32, text: u32) -> Procedure {
    if index > 0xFF {
        return Err(message());
    }
    let units = units(&mut state.guest, text)?;
    let bar = held(state.bars, hwnd)?;
    let Some(part) = bar.parts.get_mut(host_len(index)) else {
        return done(0);
    };
    part.text = units;
    ask(Request::Call(Function::Invalidate, vec![hwnd.0, 0, 1]), Next::Answered(1))
}

/// SB_GETTEXTLENGTHW と SB_GETTEXTW: `index` 番目の区画の文字の長さを返し、`out` があれば文字を書く。
///
/// # 契約
/// - 拒む: 無い区画、状態の無い帯、書けない番地
/// - 後: 文字の数 @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn text(state: &mut Bars<'_>, hwnd: Hwnd, index: u32, out: Option<u32>) -> Procedure {
    let found = held(state.bars, hwnd)?.parts.get(host_len(index)).ok_or_else(message)?.text.clone();
    let length = u32::try_from(found.len()).map_err(|_| message())?;
    if let Some(out) = out {
        let bytes: Vec<u8> = found.into_iter().chain([0]).flat_map(u16::to_le_bytes).collect();
        state.guest.write(Va::new(out), &bytes).map_err(|_| message())?;
    }
    done(length)
}
