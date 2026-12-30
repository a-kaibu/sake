//! 入力文脈の状態を書き、変わったことを WM_IME_NOTIFY で知らせる関数 (`ImmSetOpenStatus`・`ImmSetConversionStatus`・
//! `ImmSetCompositionFontA`)。知らせは一つずつ、最後のエラーを 0 にしてから送り、全て送ったら TRUE と最後のエラー 0 で終える。

use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;
use sake_user32_core::send::Send;
use sake_winapi::args::{Bool32, Flags, Himc, Hwnd, Lparam, Lresult, MessageNumber, Wparam};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{Status, held};
use crate::Imm32Case;
use crate::window::Imm;

/// WM_IME_NOTIFY。
pub(super) const WM_IME_NOTIFY: MessageNumber = MessageNumber(0x0282);
/// IMN_SETCONVERSIONMODE。
const IMN_SETCONVERSIONMODE: u32 = 6;
/// IMN_SETSENTENCEMODE。
const IMN_SETSENTENCEMODE: u32 = 7;
/// IMN_SETOPENSTATUS。
const IMN_SETOPENSTATUS: u32 = 8;
/// IMN_SETCOMPOSITIONFONT。
const IMN_SETCOMPOSITIONFONT: u32 = 10;

/// 最後のエラーを 0 にしてから送る知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice(pub Send);

impl Ask for Notice {
    type Reply = Lresult;
}

/// 送る知らせの番号 (送る順)。
pub(super) type Codes = [Option<u32>; 3];

/// 送り残した知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Telling {
    /// 送り先。
    target: Hwnd,
    /// 残りの番号 (送る順)。
    rest: Codes,
}

/// 状態が `before` から `after` に変わったときに送る番号。
pub(super) const fn notices(before: Status, after: Status) -> Codes {
    [
        if before.open == after.open { None } else { Some(IMN_SETOPENSTATUS) },
        if before.conversion == after.conversion { None } else { Some(IMN_SETCONVERSIONMODE) },
        if before.sentence == after.sentence { None } else { Some(IMN_SETSENTENCEMODE) },
    ]
}

/// 一手の結果。
type Told = Step<Notice, Telling>;

/// 全て送り終えた答え。
const fn told() -> Told {
    Step::Done(Answer::fail(WinError::SUCCESS, TRUE))
}

/// NULL の入力文脈へ書く答え。
const fn no_context() -> Told {
    Step::Done(Answer::fail(WinError::INVALID_HANDLE, FALSE))
}

/// `rest` の次の一つを送る。無いか、送り先が壊れていれば終える。
fn send_next(state: &Imm<'_>, Telling { target, rest }: Telling) -> Told {
    let [first, second, third] = rest;
    let (code, rest) = match (first, second, third) {
        (Some(code), second, third) => (code, [second, third, None]),
        (None, Some(code), third) => (code, [third, None, None]),
        (None, None, Some(code)) => (code, [None; 3]),
        (None, None, None) => return told(),
    };
    if state.desk.thread_of(target).is_none() {
        return told();
    }
    let send = Send { hwnd: target, message: WM_IME_NOTIFY, wparam: Wparam(code), lparam: Lparam(0) };
    Step::Ask(Notice(send), Telling { target, rest })
}

/// `context` の付いたウィンドウにフォーカスがあれば、そのウィンドウへ `codes` を知らせる。
fn tell(state: &Imm<'_>, context: Himc, codes: Codes) -> Told {
    let focus = state.desk.focus(state.thread).filter(|focus| state.desk.association(*focus).is_none_or(|own| own == context.0));
    match focus {
        Some(target) => send_next(state, Telling { target, rest: codes }),
        None => told(),
    }
}

/// 入力文脈の状態を `change` で書き換え、変わった欄を知らせる。
fn replace(state: &mut Imm<'_>, context: Himc, change: impl FnOnce(Status) -> Status) -> Result<Told, Halt> {
    let Some(before) = held(state, context)? else { return Ok(no_context()) };
    let after = change(before);
    state.contexts.statuses.insert(context.0, after);
    Ok(tell(state, context, notices(before, after)))
}

/// `ImmSetOpenStatus(入力文脈, 開くか)`。NULL は FALSE と ERROR_INVALID_HANDLE。
///
/// # 契約
/// - 順序: 状態を書いてから知らせる @test(sake::guests japan::imewnd::the_japanese_host_matches_windows) @test(sake::guests imewnd::the_default_host_matches_windows)
pub enum ImmSetOpenStatus {}

impl Operation for ImmSetOpenStatus {
    type Args = (Himc, Bool32);
    type State<'a> = Imm<'a>;
    type Ask = Notice;
    type Next = Telling;

    fn start(mut state: Imm<'_>, (context, open): (Himc, Bool32)) -> Result<Told, Halt> {
        replace(&mut state, context, |before| Status { open: open.0, ..before })
    }

    fn resume(state: Imm<'_>, next: Telling, _: Lresult) -> Result<Told, Halt> {
        Ok(send_next(&state, next))
    }
}

/// `ImmSetConversionStatus(入力文脈, 変換の方式, 文の方式)`。NULL は FALSE と ERROR_INVALID_HANDLE。
///
/// # 契約
/// - 順序: 状態を書いてから知らせる @test(sake::guests japan::imestatus::the_japanese_host_matches_windows) @test(sake::guests imewnd::the_default_host_matches_windows)
pub enum ImmSetConversionStatus {}

impl Operation for ImmSetConversionStatus {
    type Args = (Himc, Flags, Flags);
    type State<'a> = Imm<'a>;
    type Ask = Notice;
    type Next = Telling;

    fn start(mut state: Imm<'_>, (context, conversion, sentence): (Himc, Flags, Flags)) -> Result<Told, Halt> {
        replace(&mut state, context, |before| Status { conversion: conversion.0, sentence: sentence.0, ..before })
    }

    fn resume(state: Imm<'_>, next: Telling, _: Lresult) -> Result<Told, Halt> {
        Ok(send_next(&state, next))
    }
}

/// `ImmSetCompositionFontA(入力文脈, LOGFONTA)`。LOGFONTA を読み、IMN_SETCOMPOSITIONFONT を (同じ値でも) 知らせる。フォントを読み返す
/// 関数は互換層の表に無い。NULL の入力文脈は FALSE と ERROR_INVALID_HANDLE。
///
/// # 契約
/// - 拒む: 1252 の Windows の NULL でない入力文脈と、既定の他の入力文脈
/// - 後: 知らせてから TRUE @test(sake::guests japan::imestatus::the_japanese_host_matches_windows)
pub enum ImmSetCompositionFontA {}

impl Operation for ImmSetCompositionFontA {
    type Args = (Himc, Va);
    type State<'a> = Imm<'a>;
    type Ask = Notice;
    type Next = Telling;

    fn start(mut state: Imm<'_>, (context, font): (Himc, Va)) -> Result<Told, Halt> {
        if held(&state, context)?.is_none() {
            return Ok(no_context());
        }
        match state.page {
            CodePage::Western => return Err(Halt::Refused(Imm32Case::WesternCompositionFont.into())),
            CodePage::Japanese => {}
        }
        state.guest.read::<60>(font)?;
        Ok(tell(&state, context, [Some(IMN_SETCOMPOSITIONFONT), None, None]))
    }

    fn resume(state: Imm<'_>, next: Telling, _: Lresult) -> Result<Told, Halt> {
        Ok(send_next(&state, next))
    }
}
