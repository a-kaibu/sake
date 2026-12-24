//! 入力文脈の状態 (imm32 の `ImmGetOpenStatus`・`ImmSetOpenStatus`・`ImmGetConversionStatus`・`ImmSetConversionStatus`)、
//! 変換中の文字のフォント (`ImmSetCompositionFontA`) と、既定の IME のウィンドウ (`ImmGetDefaultIMEWnd`)。
//!
//! 全て Windows 実機 (guest/imewnd.golden・imewnd.ja-golden・imestatus.ja-golden) で測った:
//! - 初めは閉じていて、文の方式は 8 (IME_SMODE_PHRASEPREDICT)、変換の方式は 1 (IME_CMODE_NATIVE)、日本語版 Windows では 0x19
//!   (IME_CMODE_NATIVE・IME_CMODE_FULLSHAPE・IME_CMODE_ROMAN)。
//! - 開け閉めの値は渡したまま覚え、1 から 2 も変化になる。
//! - NULL でない入力文脈なら、読むのも書くのも最後のエラーは 0 になり、書くのは同じ値でも TRUE。
//! - NULL の入力文脈は、書けば FALSE と ERROR_INVALID_HANDLE、読めば 0 で最後のエラーを変えない。
//! - 値が変わり、その入力文脈の付いたウィンドウにフォーカスがあれば、そのウィンドウへ WM_IME_NOTIFY (IMN_SETOPENSTATUS か、変わった方の
//!   IMN_SETCONVERSIONMODE・IMN_SETSENTENCEMODE をこの順) を送る。
//!   変換中の文字のフォントは、同じ値でも IMN_SETCOMPOSITIONFONT を送る。
//! - ImmGetDefaultIMEWnd は、NULL とこのスレッドのウィンドウなら、ウィンドウのあるスレッドに一つの既定の IME のウィンドウ。ウィンドウの無い
//!   スレッドの NULL は NULL。どれも最後のエラーを変えない。無いウィンドウは NULL と ERROR_INVALID_WINDOW_HANDLE。

#[cfg(kani)]
mod proofs;

use crate::win::args::{Bool32, Flags, Himc};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Imm32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::imm32::Imm32;
use crate::win::user32::Hwnd;

use super::needs;

/// 入力文脈の状態の関数。
pub static APIS: [Api; 6] = [
    api!(Imm32, "ImmGetOpenStatus", typed imm_get_open_status),
    api!(Imm32, "ImmSetOpenStatus", typed imm_set_open_status),
    api!(Imm32, "ImmGetConversionStatus", typed imm_get_conversion_status),
    api!(Imm32, "ImmSetConversionStatus", typed imm_set_conversion_status),
    api!(Imm32, "ImmSetCompositionFontA", typed imm_set_composition_font_a),
    api!(Imm32, "ImmGetDefaultIMEWnd", typed imm_get_default_ime_wnd),
];

/// IMN_SETCONVERSIONMODE。
const IMN_SETCONVERSIONMODE: u32 = 6;
/// IMN_SETSENTENCEMODE。
const IMN_SETSENTENCEMODE: u32 = 7;
/// IMN_SETOPENSTATUS。
const IMN_SETOPENSTATUS: u32 = 8;
/// IMN_SETCOMPOSITIONFONT。
const IMN_SETCOMPOSITIONFONT: u32 = 10;

/// 入力文脈の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// IME を開いているか (ImmSetOpenStatus の値のまま。0 なら閉じている)。
    pub open: u32,
    /// 変換の方式 (IME_CMODE_* の組)。
    pub conversion: u32,
    /// 文の方式 (IME_SMODE_* の組)。
    pub sentence: u32,
}

impl Status {
    /// 作ったばかりの入力文脈の状態。
    ///
    /// # 契約
    /// - 後: 閉じていて、文の方式は 8、変換の方式は 1252 なら 1、932 なら 0x19 @test(sake::guests imewnd::the_default_host_matches_windows) @test(sake::guests imewnd_matches_japanese_windows)
    #[must_use]
    pub const fn initial(page: CodePage) -> Status {
        match page {
            CodePage::Western => Status { open: 0, conversion: 0x01, sentence: 8 },
            CodePage::Japanese => Status { open: 0, conversion: 0x19, sentence: 8 },
        }
    }
}

/// 状態が `before` から `after` に変わったときに送る WM_IME_NOTIFY の番号 (送る順)。
///
/// # 契約
/// - 後: 変わった欄だけの、IMN_SETOPENSTATUS・IMN_SETCONVERSIONMODE・IMN_SETSENTENCEMODE @kani(imm_status_notices) @test(sake::guests imewnd_matches_japanese_windows)
///
/// 篩型で絞らない: 方式はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Status, Status) -> [Option<u32>; 3])]
pub const fn notices(before: Status, after: Status) -> [Option<u32>; 3] {
    [
        if before.open == after.open { None } else { Some(IMN_SETOPENSTATUS) },
        if before.conversion == after.conversion { None } else { Some(IMN_SETCONVERSIONMODE) },
        if before.sentence == after.sentence { None } else { Some(IMN_SETSENTENCEMODE) },
    ]
}

/// 入力文脈 `context` の状態。`default` は呼んだスレッドの既定の入力文脈、`written` は書いた状態。
///
/// # 契約
/// - 拒む: 既定の他の入力文脈なら UnknownContext @kani(imm_held_status)
/// - 後: NULL は `None`。他は書いた状態で、まだ書いていなければ [`Status::initial`] @kani(imm_held_status) @test(sake::guests imewnd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 入力文脈の番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, Option<u32>, Option<Status>, CodePage) -> Result<Option<Status>, Imm32Case>)]
pub const fn held(context: u32, default: Option<u32>, written: Option<Status>, page: CodePage) -> Result<Option<Status>, Imm32Case> {
    if context == 0 {
        return Ok(None);
    }
    let Some(default) = default else { return Err(Imm32Case::UnknownContext) };
    if default != context {
        return Err(Imm32Case::UnknownContext);
    }
    match written {
        Some(written) => Ok(Some(written)),
        None => Ok(Some(Status::initial(page))),
    }
}

/// 呼んだスレッドの入力文脈 `context` の状態 ([`held`])。
///
/// # 契約
/// - 拒む: [`held`] の拒むものなら `End`
/// - 後: NULL は `None`。他は今の状態 @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 入力文脈の番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Imm32>, &str, u32) -> Result<Option<Status>, End>)]
fn status(ctx: &Ctx<'_, '_, Imm32>, api: &'static str, context: u32) -> Result<Option<Status>, End> {
    let default = ctx.dll().defaults.get(&ctx.thread()).copied();
    let written = ctx.dll().statuses.get(&context).copied();
    held(context, default, written, ctx.core().code_page).map_err(|case| unsupported(api, case))
}

/// ImmGetDefaultIMEWnd の引数のウィンドウが、呼んだスレッドの既定の IME のウィンドウを答えるものか。`own` は、在るウィンドウなら
/// 呼んだスレッドのものか。
///
/// # 契約
/// - 拒む: 他のスレッドのウィンドウなら OtherThreadsWindow @kani(imm_answers_default_window)
/// - 後: NULL と自分のウィンドウは真、無いウィンドウは偽 @kani(imm_answers_default_window) @test(sake::guests imewnd::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Hwnd, Option<bool>) -> Result<bool, Imm32Case>)]
pub const fn answers(hwnd: Hwnd, own: Option<bool>) -> Result<bool, Imm32Case> {
    if hwnd.0 == 0 {
        return Ok(true);
    }
    match own {
        Some(true) => Ok(true),
        Some(false) => Err(Imm32Case::OtherThreadsWindow),
        None => Ok(false),
    }
}

/// 入力文脈 `context` の状態を `after` にし、変わったことを知らせる。
///
/// # 契約
/// - 拒む: 知らせる列を始められなければ `End`
/// - 後: 状態を書き、TRUE と最後のエラー 0。変わり、入力文脈の付いたウィンドウにフォーカスがあれば [`notices`] を送ってから @test(sake::guests imewnd_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を書いた後で列を始める途中で止まる
/// - 順序: 状態を書いてから知らせる
///
/// 篩型で絞らない: 入力文脈の番号と状態はどの値でも (書いて比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, u32, Status, Status) -> Result<Reply, End>)]
fn replace(ctx: &mut Ctx<'_, '_, Imm32>, context: u32, before: Status, after: Status) -> Result<Reply, End> {
    ctx.dll_mut().statuses.insert(context, after);
    tell(ctx, context, notices(before, after))
}

/// 入力文脈 `context` の `notices` を、その付いたフォーカスのあるウィンドウへ送り、TRUE で終える。
///
/// # 契約
/// - 拒む: 知らせる列を始められなければ `End`
/// - 後: `context` の付いたウィンドウにフォーカスがあれば、`notices` を順に送る。TRUE と最後のエラー 0 @test(sake::guests imewnd_matches_japanese_windows) @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 入力文脈の番号と知らせはどの値でも (比べて送るだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, u32, [Option<u32>; 3]) -> Result<Reply, End>)]
fn tell(ctx: &mut Ctx<'_, '_, Imm32>, context: u32, notices: [Option<u32>; 3]) -> Result<Reply, End> {
    let focus = needs::focus(ctx).filter(|focus| ctx.dll().associations.get(focus).is_none_or(|own| *own == context));
    match focus {
        Some(focus) if notices != [None; 3] => needs::notify(ctx, focus, notices),
        Some(_) | None => ctx.fail(WinError::SUCCESS, TRUE),
    }
}

/// `ImmGetOpenStatus(入力文脈)`。
///
/// # 契約
/// - 拒む: [`status`] の拒むものなら `End`
/// - 後: 開け閉めの値と最後のエラー 0。NULL は FALSE で最後のエラーを変えない @test(sake::guests imewnd::the_default_host_matches_windows) @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Himc,)) -> Result<Reply, End>)]
fn imm_get_open_status(ctx: &mut Ctx<'_, '_, Imm32>, (context,): (Himc,)) -> Result<Reply, End> {
    let Some(now) = status(ctx, "ImmGetOpenStatus", context.0)? else { return Ok(Reply::Return(FALSE)) };
    ctx.fail(WinError::SUCCESS, now.open)
}

/// `ImmSetOpenStatus(入力文脈, 開くか)`。
///
/// # 契約
/// - 拒む: [`status`] と [`replace`] の拒むものなら `End`
/// - 後: [`replace`]。NULL は FALSE と ERROR_INVALID_HANDLE @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`replace`] の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Himc, Bool32)) -> Result<Reply, End>)]
fn imm_set_open_status(ctx: &mut Ctx<'_, '_, Imm32>, (context, open): (Himc, Bool32)) -> Result<Reply, End> {
    let Some(before) = status(ctx, "ImmSetOpenStatus", context.0)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    replace(ctx, context.0, before, Status { open: open.0, ..before })
}

/// `ImmGetConversionStatus(入力文脈, 変換の方式の番地, 文の方式の番地)`。
///
/// # 契約
/// - 拒む: [`status`] の拒むものと、どちらかの番地が NULL なら `End`
/// - 後: 二つの方式を書いて TRUE と最後のエラー 0。NULL の入力文脈は何も書かずに FALSE で、最後のエラーを変えない @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Himc, Va, Va)) -> Result<Reply, End>)]
fn imm_get_conversion_status(ctx: &mut Ctx<'_, '_, Imm32>, (context, conversion, sentence): (Himc, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ImmGetConversionStatus";
    let Some(now) = status(ctx, API, context.0)? else { return Ok(Reply::Return(FALSE)) };
    if conversion.get() == 0 || sentence.get() == 0 {
        return Err(unsupported(API, Imm32Case::NullStatusOut));
    }
    for (addr, value) in [(conversion, now.conversion), (sentence, now.sentence)] {
        if let Err(reply) = ctx.write_or_raise(addr, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    ctx.fail(WinError::SUCCESS, TRUE)
}

/// `ImmSetConversionStatus(入力文脈, 変換の方式, 文の方式)`。
///
/// # 契約
/// - 拒む: [`status`] と [`replace`] の拒むものなら `End`
/// - 後: [`replace`]。NULL は FALSE と ERROR_INVALID_HANDLE @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`replace`] の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Himc, Flags, Flags)) -> Result<Reply, End>)]
fn imm_set_conversion_status(ctx: &mut Ctx<'_, '_, Imm32>, (context, conversion, sentence): (Himc, Flags, Flags)) -> Result<Reply, End> {
    let Some(before) = status(ctx, "ImmSetConversionStatus", context.0)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    replace(ctx, context.0, before, Status { conversion: conversion.0, sentence: sentence.0, ..before })
}

/// `ImmSetCompositionFontA(入力文脈, LOGFONTA)`。フォントを読み返す関数は互換層の表に無い。
///
/// # 契約
/// - 拒む: 1252 の Windows と、[`status`] と [`tell`] の拒むものなら `End`
/// - 後: LOGFONTA を読み、IMN_SETCOMPOSITIONFONT を (同じ値でも) 知らせて TRUE、最後のエラーは 0。NULL の入力文脈なら FALSE と ERROR_INVALID_HANDLE。読めなければ access violation @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`tell`] の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Himc, Va)) -> Result<Reply, End>)]
fn imm_set_composition_font_a(ctx: &mut Ctx<'_, '_, Imm32>, (context, font): (Himc, Va)) -> Result<Reply, End> {
    const API: &str = "ImmSetCompositionFontA";
    match ctx.core().code_page {
        CodePage::Western => return Err(unsupported(API, Imm32Case::WesternCompositionFont)),
        CodePage::Japanese => {}
    }
    if status(ctx, API, context.0)?.is_none() {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    match ctx.read_or_raise::<[u8; 60]>(font)? {
        Ok(_) => tell(ctx, context.0, [Some(IMN_SETCOMPOSITIONFONT), None, None]),
        Err(reply) => Ok(reply),
    }
}

/// `ImmGetDefaultIMEWnd(ウィンドウ)`。
///
/// # 契約
/// - 拒む: [`answers`] の拒むものと、既定の IME のウィンドウなら `End`
/// - 後: このスレッドの既定の IME のウィンドウ (ウィンドウの無いスレッドの NULL は 0)。無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Hwnd,)) -> Result<Reply, End>)]
fn imm_get_default_ime_wnd(ctx: &mut Ctx<'_, '_, Imm32>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    let own = needs::window_thread(ctx, hwnd).map(|owner| owner == ctx.thread());
    if !answers(hwnd, own).map_err(|case| unsupported("ImmGetDefaultIMEWnd", case))? {
        return needs::missing_window(ctx, hwnd);
    }
    let window = needs::default_window(ctx)?;
    Ok(Reply::Return(window.map_or(0, |window| window.0)))
}
