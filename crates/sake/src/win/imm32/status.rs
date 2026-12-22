//! 入力文脈の状態 (imm32 の `ImmGetOpenStatus`・`ImmSetOpenStatus`・`ImmGetConversionStatus`・`ImmSetConversionStatus`) と、
//! 既定の IME のウィンドウ (`ImmGetDefaultIMEWnd`)。
//!
//! 全て Windows 実機 (guest/imewnd.golden・imewnd.ja-golden) で測った:
//! - 初めは閉じていて、文の方式は 8 (IME_SMODE_PHRASEPREDICT)、変換の方式は 1 (IME_CMODE_NATIVE)、日本語版 Windows では 0x19
//!   (IME_CMODE_NATIVE・IME_CMODE_FULLSHAPE・IME_CMODE_ROMAN)。
//! - NULL でない入力文脈なら、読むのも書くのも最後のエラーは 0 になり、書くのは同じ値でも TRUE。
//! - NULL の入力文脈は、書けば FALSE と ERROR_INVALID_HANDLE、読めば 0 で最後のエラーを変えない。
//! - 値が変わり、その入力文脈の付いたウィンドウにフォーカスがあれば、そのウィンドウへ WM_IME_NOTIFY (IMN_SETOPENSTATUS か、変わった方の
//!   IMN_SETCONVERSIONMODE・IMN_SETSENTENCEMODE をこの順) を送る。
//! - ImmGetDefaultIMEWnd は、NULL とこのスレッドのウィンドウなら、ウィンドウのあるスレッドに一つの既定の IME のウィンドウ。ウィンドウの無い
//!   スレッドの NULL は NULL。どれも最後のエラーを変えない。無いウィンドウは NULL と ERROR_INVALID_WINDOW_HANDLE。

#[cfg(kani)]
mod proofs;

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

use super::{context, needs};

/// 入力文脈の状態の関数。
pub static APIS: [Api; 5] = [
    api!(Imm32, "ImmGetOpenStatus", imm_get_open_status),
    api!(Imm32, "ImmSetOpenStatus", imm_set_open_status),
    api!(Imm32, "ImmGetConversionStatus", imm_get_conversion_status),
    api!(Imm32, "ImmSetConversionStatus", imm_set_conversion_status),
    api!(Imm32, "ImmGetDefaultIMEWnd", imm_get_default_ime_wnd),
];

/// IMN_SETCONVERSIONMODE。
const IMN_SETCONVERSIONMODE: u32 = 6;
/// IMN_SETSENTENCEMODE。
const IMN_SETSENTENCEMODE: u32 = 7;
/// IMN_SETOPENSTATUS。
const IMN_SETOPENSTATUS: u32 = 8;

/// 入力文脈の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// IME を開いているか。
    pub open: bool,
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
            CodePage::Western => Status { open: false, conversion: 0x01, sentence: 8 },
            CodePage::Japanese => Status { open: false, conversion: 0x19, sentence: 8 },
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

/// 入力文脈 `context` (NULL でない) の状態。
///
/// # 契約
/// - 拒む: 呼んだスレッドの既定の他の入力文脈なら `End`
/// - 後: 書いた状態。まだ書いていなければ [`Status::initial`] @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 入力文脈の番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Imm32>, &str, u32) -> Result<Status, End>)]
fn status(ctx: &Ctx<'_, '_, Imm32>, api: &'static str, context: u32) -> Result<Status, End> {
    if ctx.dll().defaults.get(&ctx.thread()) != Some(&context) {
        return Err(unsupported(api, Imm32Case::UnknownContext));
    }
    Ok(ctx.dll().statuses.get(&context).copied().unwrap_or(Status::initial(ctx.core().code_page)))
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
    let focus = needs::focus(ctx).filter(|focus| ctx.dll().associations.get(focus).is_none_or(|own| *own == context));
    match focus {
        Some(focus) if before != after => needs::notify(ctx, focus, notices(before, after)),
        Some(_) | None => ctx.fail(WinError::SUCCESS, TRUE),
    }
}

/// `ImmGetOpenStatus(入力文脈)`。
///
/// # 契約
/// - 拒む: [`status`] の拒むものなら `End`
/// - 後: 開いていれば TRUE と最後のエラー 0。NULL は FALSE で最後のエラーを変えない @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (u32,)) -> Result<Reply, End>)]
fn imm_get_open_status(ctx: &mut Ctx<'_, '_, Imm32>, (context,): (u32,)) -> Result<Reply, End> {
    if context == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let open = status(ctx, "ImmGetOpenStatus", context)?.open;
    ctx.fail(WinError::SUCCESS, u32::from(open))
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
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (u32, u32)) -> Result<Reply, End>)]
fn imm_set_open_status(ctx: &mut Ctx<'_, '_, Imm32>, (context, open): (u32, u32)) -> Result<Reply, End> {
    if context == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let before = status(ctx, "ImmSetOpenStatus", context)?;
    replace(ctx, context, before, Status { open: open != 0, ..before })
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
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn imm_get_conversion_status(ctx: &mut Ctx<'_, '_, Imm32>, (context, conversion, sentence): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ImmGetConversionStatus";
    if context == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let now = status(ctx, API, context)?;
    if conversion == 0 || sentence == 0 {
        return Err(unsupported(API, Imm32Case::NullStatusOut));
    }
    for (addr, value) in [(conversion, now.conversion), (sentence, now.sentence)] {
        if let Err(reply) = ctx.write_or_raise(Va::new(addr), &value.to_le_bytes())? {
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
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn imm_set_conversion_status(ctx: &mut Ctx<'_, '_, Imm32>, (context, conversion, sentence): (u32, u32, u32)) -> Result<Reply, End> {
    if context == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let before = status(ctx, "ImmSetConversionStatus", context)?;
    replace(ctx, context, before, Status { conversion, sentence, ..before })
}

/// `ImmGetDefaultIMEWnd(ウィンドウ)`。
///
/// # 契約
/// - 拒む: 他のスレッドのウィンドウと既定の IME のウィンドウなら `End`
/// - 後: このスレッドの既定の IME のウィンドウ (ウィンドウの無いスレッドの NULL は 0)。無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE @test(sake::guests imewnd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (Hwnd,)) -> Result<Reply, End>)]
fn imm_get_default_ime_wnd(ctx: &mut Ctx<'_, '_, Imm32>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if hwnd.0 != 0 {
        if needs::window_thread(ctx, hwnd).is_none() {
            return needs::missing_window(ctx, hwnd);
        }
        context::own_window(ctx, "ImmGetDefaultIMEWnd", hwnd)?;
    }
    let window = needs::default_window(ctx)?;
    Ok(Reply::Return(window.map_or(0, |window| window.0)))
}
