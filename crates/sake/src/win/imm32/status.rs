//! 入力文脈の IME の開閉・変換の状態・変換中の文字のフォント (imm32 の `ImmSetOpenStatus`・`ImmGetOpenStatus`・
//! `ImmSetConversionStatus`・`ImmGetConversionStatus`・`ImmSetCompositionFontA`)。
//!
//! 日本語版 Windows 実機 (808、guest/imestatus.ja-golden) の規則:
//! - 始めは閉じていて、変換の状態は 0x19 (ひらがな・全角・ローマ字)、文の状態は 8 (句の変換)。
//! - 値が変わるときだけ、その入力文脈を使うフォーカスのあるウィンドウへ WM_IME_NOTIFY を送る (フォーカスが無ければ送らない)。
//!   変換中の文字のフォントは同じ値でも送る。
//! - NULL の入力文脈は 0 を返す。替える関数は最後のエラーを ERROR_INVALID_HANDLE にし、問う関数は変えない。
//! - 他は TRUE か状態を返し、最後のエラーを 0 にする。

#[cfg(kani)]
mod proofs;

use crate::guest::Va;

use crate::end::End;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Imm32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::imm32::Imm32;

/// IME の状態の関数。
pub static APIS: [Api; 5] = [
    api!(Imm32, "ImmGetConversionStatus", imm_get_conversion_status),
    api!(Imm32, "ImmGetOpenStatus", imm_get_open_status),
    api!(Imm32, "ImmSetCompositionFontA", imm_set_composition_font_a),
    api!(Imm32, "ImmSetConversionStatus", imm_set_conversion_status),
    api!(Imm32, "ImmSetOpenStatus", imm_set_open_status),
];

/// WM_IME_NOTIFY の IMN_SETCONVERSIONMODE。
const IMN_SETCONVERSIONMODE: u32 = 6;
/// WM_IME_NOTIFY の IMN_SETSENTENCEMODE。
const IMN_SETSENTENCEMODE: u32 = 7;
/// WM_IME_NOTIFY の IMN_SETOPENSTATUS。
const IMN_SETOPENSTATUS: u32 = 8;
/// WM_IME_NOTIFY の IMN_SETCOMPOSITIONFONT。
const IMN_SETCOMPOSITIONFONT: u32 = 10;

/// 入力文脈の IME の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// 開閉 (ImmSetOpenStatus の値)。
    pub open: u32,
    /// 変換の状態 (IME_CMODE_*)。
    pub conversion: u32,
    /// 文の状態 (IME_SMODE_*)。
    pub sentence: u32,
}

impl Status {
    /// 作ったばかりの入力文脈の状態。
    pub const FIRST: Self = Self { open: 0, conversion: 0x19, sentence: 8 };
}

/// 状態が `before` から `after` へ変わるときに送る WM_IME_NOTIFY の番号 (送る順)。
///
/// # 契約
/// - 後: 変わった値だけ、開閉・変換の状態・文の状態の順の番号 @kani(imm_status_notices) @test(sake::guests imestatus_matches_japanese_windows)
///
/// 篩型で絞らない: 状態はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Status, Status) -> [Option<u32>; 3])]
#[must_use]
pub const fn notices(before: Status, after: Status) -> [Option<u32>; 3] {
    [
        if before.open == after.open { None } else { Some(IMN_SETOPENSTATUS) },
        if before.conversion == after.conversion { None } else { Some(IMN_SETCONVERSIONMODE) },
        if before.sentence == after.sentence { None } else { Some(IMN_SETSENTENCEMODE) },
    ]
}

/// 入力文脈 `context` の今の状態。NULL なら `None`。
///
/// # 契約
/// - 拒む: IME の無い 1252 の Windows (測っていない) と、呼び出したスレッドの既定の他の入力文脈なら `End`
/// - 後: 替えた状態か [`Status::FIRST`] @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Imm32>, &str, u32) -> Result<Option<Status>, End>)]
fn status(ctx: &Ctx<'_, '_, Imm32>, api: &'static str, context: u32) -> Result<Option<Status>, End> {
    match ctx.core().code_page {
        CodePage::Western => return Err(unsupported(api, Imm32Case::StatusWithoutIme)),
        CodePage::Japanese => {}
    }
    if context == 0 {
        return Ok(None);
    }
    if ctx.dll().defaults.get(&ctx.thread()) != Some(&context) {
        return Err(unsupported(api, Imm32Case::UnknownContext));
    }
    Ok(Some(ctx.dll().statuses.get(&context).copied().unwrap_or(Status::FIRST)))
}

/// 入力文脈 `context` の状態を `change` で替え、変わった値を知らせて TRUE を返す。
///
/// # 契約
/// - 拒む: [`status`] と [`super::needs::notify`] の拒むものなら `End`
/// - 後: NULL なら FALSE と ERROR_INVALID_HANDLE。他は状態を替え、[`notices`] を送って TRUE、最後のエラーは 0 @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を替えた後で知らせる途中で止まる
/// - 順序: 状態を替えてから知らせる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, &str, u32, _) -> Result<Reply, End>)]
fn set(ctx: &mut Ctx<'_, '_, Imm32>, api: &'static str, context: u32, change: impl FnOnce(Status) -> Status) -> Result<Reply, End> {
    let Some(before) = status(ctx, api, context)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    let after = change(before);
    ctx.dll_mut().statuses.insert(context, after);
    super::needs::notify(ctx, api, notices(before, after).into_iter().flatten().collect())
}

/// `ImmSetOpenStatus(入力文脈, 開くか)`。
///
/// # 契約
/// - 拒む: [`set`] の拒むものなら `End`
/// - 後: 開閉を替える ([`set`]) @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (u32, u32)) -> Result<Reply, End>)]
fn imm_set_open_status(ctx: &mut Ctx<'_, '_, Imm32>, (context, open): (u32, u32)) -> Result<Reply, End> {
    set(ctx, "ImmSetOpenStatus", context, |before| Status { open, ..before })
}

/// `ImmSetConversionStatus(入力文脈, 変換の状態, 文の状態)`。
///
/// # 契約
/// - 拒む: [`set`] の拒むものなら `End`
/// - 後: 変換の状態と文の状態を替える ([`set`]) @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn imm_set_conversion_status(ctx: &mut Ctx<'_, '_, Imm32>, (context, conversion, sentence): (u32, u32, u32)) -> Result<Reply, End> {
    set(ctx, "ImmSetConversionStatus", context, |before| Status { conversion, sentence, ..before })
}

/// `ImmGetOpenStatus(入力文脈)`。
///
/// # 契約
/// - 拒む: [`status`] の拒むものなら `End`
/// - 後: 開閉。最後のエラーは 0 (NULL なら 0 を返して変えない) @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (u32,)) -> Result<Reply, End>)]
fn imm_get_open_status(ctx: &mut Ctx<'_, '_, Imm32>, (context,): (u32,)) -> Result<Reply, End> {
    match status(ctx, "ImmGetOpenStatus", context)? {
        Some(status) => ctx.fail(WinError::SUCCESS, status.open),
        None => Ok(Reply::Return(FALSE)),
    }
}

/// `ImmGetConversionStatus(入力文脈, 変換の状態の出力, 文の状態の出力)`。
///
/// # 契約
/// - 拒む: [`status`] の拒むもの、NULL の出力 (測っていない) なら `End`
/// - 後: 二つの状態を書いて TRUE、最後のエラーは 0 (NULL の入力文脈なら何も書かず FALSE を返して変えない)。書けなければ access violation @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を書く途中で止まる
/// - 順序: 変換の状態を書いてから文の状態を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn imm_get_conversion_status(ctx: &mut Ctx<'_, '_, Imm32>, (context, conversion, sentence): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ImmGetConversionStatus";
    let Some(status) = status(ctx, API, context)? else { return Ok(Reply::Return(FALSE)) };
    if conversion == 0 || sentence == 0 {
        return Err(unsupported(API, Imm32Case::NullStatusOutput));
    }
    for (addr, value) in [(conversion, status.conversion), (sentence, status.sentence)] {
        if let Err(reply) = ctx.write_or_raise(Va::new(addr), &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    ctx.fail(WinError::SUCCESS, TRUE)
}

/// `ImmSetCompositionFontA(入力文脈, LOGFONTA)`。フォントを読み返す関数は互換層の表に無い。
///
/// # 契約
/// - 拒む: [`status`] と [`super::needs::notify`] の拒むものなら `End`
/// - 後: LOGFONTA を読み、IMN_SETCOMPOSITIONFONT を (同じ値でも) 知らせて TRUE、最後のエラーは 0。NULL の入力文脈なら FALSE と ERROR_INVALID_HANDLE。読めなければ access violation @test(sake::guests imestatus_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 知らせる途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imm32>, (u32, u32)) -> Result<Reply, End>)]
fn imm_set_composition_font_a(ctx: &mut Ctx<'_, '_, Imm32>, (context, font): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ImmSetCompositionFontA";
    if status(ctx, API, context)?.is_none() {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    match ctx.read_or_raise::<[u8; 60]>(Va::new(font))? {
        Ok(_) => super::needs::notify(ctx, API, vec![IMN_SETCOMPOSITIONFONT]),
        Err(reply) => Ok(reply),
    }
}
