//! テーマの有無を問う関数 (uxtheme の `IsAppThemed`・`IsThemeActive`・`GetThemeAppProperties`)。
//!
//! 全て Windows 実機 (808、guest/uxtheme.golden と、Common-Controls 6 の manifest のある guest/uxthemev6.golden。二つの答えは
//! 同じ) で測った:
//! - IsAppThemed はプロセスで最初の呼び出しが FALSE、二度目からは TRUE。
//! - IsThemeActive は TRUE、GetThemeAppProperties は STAP_ALLOW_NONCLIENT | STAP_ALLOW_CONTROLS (3)。
//! - どれも最後のエラーを 0 にする。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::UxthemeCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::uxtheme::Uxtheme;

/// テーマの有無を問う関数。
pub static APIS: [Api; 3] = [
    api!(Uxtheme, "IsAppThemed", typed is_app_themed),
    api!(Uxtheme, "IsThemeActive", typed is_theme_active),
    api!(Uxtheme, "GetThemeAppProperties", typed get_theme_app_properties),
];

/// STAP_ALLOW_NONCLIENT | STAP_ALLOW_CONTROLS。
const APP_PROPERTIES: u32 = 0x0000_0003;

/// テーマの有無を問う関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// IsAppThemed。
    AppThemed,
    /// IsThemeActive。
    ThemeActive,
    /// GetThemeAppProperties。
    AppProperties,
}

/// 問い `question` の答え (`app_asked`: プロセスで前に IsAppThemed を呼んだか)。
///
/// # 契約
/// - 後: IsAppThemed は前に呼んでいなければ FALSE、呼んでいれば TRUE。IsThemeActive は TRUE、GetThemeAppProperties は 3 (guest/uxtheme.golden の 1 回目と 2 回目) @test(sake::guests uxtheme::the_default_host_matches_windows) @kani(uxtheme_app_themed_answer)
///
/// 篩型で絞らない: 問いと真偽を受け取るだけ
#[flux_rs::spec(fn(Question, bool) -> u32)]
#[must_use]
pub const fn answer(question: Question, app_asked: bool) -> u32 {
    match question {
        Question::AppThemed => {
            if app_asked {
                TRUE
            } else {
                FALSE
            }
        }
        Question::ThemeActive => TRUE,
        Question::AppProperties => APP_PROPERTIES,
    }
}

/// `IsAppThemed()`。
///
/// # 契約
/// - 拒む: プロセスで最初の呼び出しが uxtheme の他の関数の後 (測っていない) は `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: [`answer`] を返し、プロセスで呼んだことにし、最後のエラーを 0 にする @test(sake::guests uxtheme::the_default_host_matches_windows) @test(sake::guests uxthemev6::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼んだことにした後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 引数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, ()) -> Result<Reply, End>)]
fn is_app_themed(ctx: &mut Ctx<'_, '_, Uxtheme>, (): ()) -> Result<Reply, End> {
    let asked = ctx.dll().app_asked;
    if !asked && ctx.dll().other_asked {
        return Err(unsupported("IsAppThemed", UxthemeCase::FirstAppThemedAfterOthers));
    }
    ctx.dll_mut().app_asked = true;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(answer(Question::AppThemed, asked)))
}

/// `IsThemeActive()`。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`answer`] (TRUE) を返し、最後のエラーを 0 にする @test(sake::guests uxtheme::the_default_host_matches_windows) @test(sake::guests uxthemev6::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 他の関数を呼んだことにした後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 引数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, ()) -> Result<Reply, End>)]
fn is_theme_active(ctx: &mut Ctx<'_, '_, Uxtheme>, (): ()) -> Result<Reply, End> {
    let asked = ctx.dll().app_asked;
    ctx.dll_mut().other_asked = true;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(answer(Question::ThemeActive, asked)))
}

/// `GetThemeAppProperties()`。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`answer`] (STAP_ALLOW_NONCLIENT | STAP_ALLOW_CONTROLS、3) を返し、最後のエラーを 0 にする @test(sake::guests uxtheme::the_default_host_matches_windows) @test(sake::guests uxthemev6::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 他の関数を呼んだことにした後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 引数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, ()) -> Result<Reply, End>)]
fn get_theme_app_properties(ctx: &mut Ctx<'_, '_, Uxtheme>, (): ()) -> Result<Reply, End> {
    let asked = ctx.dll().app_asked;
    ctx.dll_mut().other_asked = true;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(answer(Question::AppProperties, asked)))
}
