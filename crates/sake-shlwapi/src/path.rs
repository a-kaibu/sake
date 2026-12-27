//! shlwapi のパスの関数 (PathRemoveFileSpec など 24 種の A と W)。
//!
//! 規則は [`rules`] (純な関数) にあり、Windows 実機の格子 (guest/pathgrid.h: 英語版の CI と日本語版の 808 で測った
//! guest/pathgrid.golden・pathgridw.golden・pathgrid.ja-golden) と全ての行で照らす。ここはゲストの文字列を読み、規則の
//! 答えのうち変わった単位だけを書き戻し、返り値を作る。
//!
//! 測った最後のエラー: W の関数は変えない。A の関数は、プロセスで初めて空でない文字列に呼んだときに一度だけ
//! ERROR_SXS_KEY_NOT_FOUND (0x36B7) にすることがあり、日本語版 (808) では PathRemoveFileSpecA の初めの呼び出しがそうする
//! (英語版の CI では PathFindFileNameA で変わる。どちらも guest/pathgrid.h の warm の行)。その後と空の文字列では変えない。
//!
//! 測っていない使い方 (NULL の文字列・NULL の拡張子の PathRenameExtension、読めない・書けない文字列、MAX_PATH を超える
//! 文字列、初めの A の呼び出しが PathRemoveFileSpecA でないとき、W の後の初めの A の呼び出し) は `Unsupported`。

mod editing;
use editing::{path_remove_file_spec_a, path_remove_file_spec_w, path_remove_backslash_a, path_remove_backslash_w, path_add_backslash_a, path_add_backslash_w, path_strip_path_a, path_strip_path_w, path_strip_to_root_a, path_strip_to_root_w, path_remove_extension_a, path_remove_extension_w, path_unquote_spaces_a, path_unquote_spaces_w, path_remove_blanks_a, path_remove_blanks_w, path_remove_args_a, path_remove_args_w, path_quote_spaces_a, path_quote_spaces_w, path_add_extension_a, path_add_extension_w, path_rename_extension_a, path_rename_extension_w};
mod finding;
use finding::{path_find_file_name_a, path_find_file_name_w, path_find_extension_a, path_find_extension_w, path_skip_root_a, path_skip_root_w, path_find_next_component_a, path_find_next_component_w, path_get_args_a, path_get_args_w};
mod asking;
use asking::{path_is_relative_a, path_is_relative_w, path_is_unc_a, path_is_unc_w, path_is_network_path_a, path_is_network_path_w, path_is_root_a, path_is_root_w, path_get_drive_number_a, path_get_drive_number_w, path_is_file_spec_a, path_is_file_spec_w, path_is_unc_server_a, path_is_unc_server_w, path_is_unc_server_share_a, path_is_unc_server_share_w};
pub(super) mod join;
mod rules;

use sake::win::state;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::cases::ShlwapiCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32::codepage::{Length, read_bytes, read_units};

use super::Shlwapi;
use self::rules::form;
use sake_shlwapi_core::path::{MAX_PATH, Answer, Buffer, DOT_EXE, Form, Op, apply, walks};

/// パスの関数。
pub static APIS: [Api; 50] = [
    api!(Shlwapi, "PathRemoveFileSpecA", path_remove_file_spec_a),
    api!(Shlwapi, "PathRemoveFileSpecW", portable path_remove_file_spec_w),
    api!(Shlwapi, "PathFindFileNameA", path_find_file_name_a),
    api!(Shlwapi, "PathFindFileNameW", portable path_find_file_name_w),
    api!(Shlwapi, "PathFindExtensionA", path_find_extension_a),
    api!(Shlwapi, "PathFindExtensionW", portable path_find_extension_w),
    api!(Shlwapi, "PathRemoveBackslashA", path_remove_backslash_a),
    api!(Shlwapi, "PathRemoveBackslashW", path_remove_backslash_w),
    api!(Shlwapi, "PathAddBackslashA", path_add_backslash_a),
    api!(Shlwapi, "PathAddBackslashW", path_add_backslash_w),
    api!(Shlwapi, "PathStripPathA", path_strip_path_a),
    api!(Shlwapi, "PathStripPathW", portable path_strip_path_w),
    api!(Shlwapi, "PathIsRelativeA", path_is_relative_a),
    api!(Shlwapi, "PathIsRelativeW", portable path_is_relative_w),
    api!(Shlwapi, "PathIsUNCA", path_is_unc_a),
    api!(Shlwapi, "PathIsUNCW", path_is_unc_w),
    api!(Shlwapi, "PathIsNetworkPathA", portable path_is_network_path_a),
    api!(Shlwapi, "PathIsNetworkPathW", portable path_is_network_path_w),
    api!(Shlwapi, "PathIsRootA", path_is_root_a),
    api!(Shlwapi, "PathIsRootW", path_is_root_w),
    api!(Shlwapi, "PathStripToRootA", path_strip_to_root_a),
    api!(Shlwapi, "PathStripToRootW", path_strip_to_root_w),
    api!(Shlwapi, "PathSkipRootA", path_skip_root_a),
    api!(Shlwapi, "PathSkipRootW", path_skip_root_w),
    api!(Shlwapi, "PathFindNextComponentA", path_find_next_component_a),
    api!(Shlwapi, "PathFindNextComponentW", path_find_next_component_w),
    api!(Shlwapi, "PathGetDriveNumberA", path_get_drive_number_a),
    api!(Shlwapi, "PathGetDriveNumberW", portable path_get_drive_number_w),
    api!(Shlwapi, "PathRemoveExtensionA", path_remove_extension_a),
    api!(Shlwapi, "PathRemoveExtensionW", portable path_remove_extension_w),
    api!(Shlwapi, "PathUnquoteSpacesA", path_unquote_spaces_a),
    api!(Shlwapi, "PathUnquoteSpacesW", path_unquote_spaces_w),
    api!(Shlwapi, "PathRemoveBlanksA", path_remove_blanks_a),
    api!(Shlwapi, "PathRemoveBlanksW", path_remove_blanks_w),
    api!(Shlwapi, "PathIsFileSpecA", path_is_file_spec_a),
    api!(Shlwapi, "PathIsFileSpecW", path_is_file_spec_w),
    api!(Shlwapi, "PathRemoveArgsA", path_remove_args_a),
    api!(Shlwapi, "PathRemoveArgsW", path_remove_args_w),
    api!(Shlwapi, "PathGetArgsA", path_get_args_a),
    api!(Shlwapi, "PathGetArgsW", path_get_args_w),
    api!(Shlwapi, "PathIsUNCServerA", path_is_unc_server_a),
    api!(Shlwapi, "PathIsUNCServerW", path_is_unc_server_w),
    api!(Shlwapi, "PathIsUNCServerShareA", path_is_unc_server_share_a),
    api!(Shlwapi, "PathIsUNCServerShareW", path_is_unc_server_share_w),
    api!(Shlwapi, "PathQuoteSpacesA", path_quote_spaces_a),
    api!(Shlwapi, "PathQuoteSpacesW", path_quote_spaces_w),
    api!(Shlwapi, "PathAddExtensionA", path_add_extension_a),
    api!(Shlwapi, "PathAddExtensionW", path_add_extension_w),
    api!(Shlwapi, "PathRenameExtensionA", path_rename_extension_a),
    api!(Shlwapi, "PathRenameExtensionW", path_rename_extension_w),
];

/// 文字列の族。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// A の関数 (既定の ANSI コードページのバイト)。
    Ansi,
    /// W の関数 (UTF-16 の単位)。
    Wide,
}

/// 族 `family` の関数 `api` が字を歩いた (`walked`) 後の最後のエラー。A の関数は、字を歩くために user32 を遅れて読み込む。
///
/// # 契約
/// - 拒む: [`needs::walk_characters`] の拒むもの
/// - 後: A の関数が歩いて、user32 がまだ読み込まれていなかったなら ERROR_SXS_KEY_NOT_FOUND、他は `None`。A の関数が歩けば user32 は読み込まれている @test(sake::guests pathwarm_matches_japanese_windows) @test(sake::guests pathgrid_matches_japanese_windows) @test(sake::guests delaymods::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`super::needs::walk_characters`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, bool) -> Result<Option<WinError>, End>)]
fn begin(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, walked: bool) -> Result<Option<WinError>, End> {
    if family == Family::Ansi && walked { super::needs::walk_characters(ctx, api) } else { Ok(None) }
}

/// ゲストの文字列 `at` (終わりの 0 まで) を単位の列で読む (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: 読めなければ `Unsupported`。kome の失敗は `End`
/// - 後: 終わりの 0 の前までの単位 (A はバイトを単位にする) @test(sake::guests pathgrid::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32) -> Result<Vec<u16>, End>)]
fn read_any(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, at: u32) -> Result<Vec<u16>, End> {
    let read = match family {
        Family::Ansi => read_bytes(ctx.process(), ctx.env(), at, Length::Terminated)?.map(|bytes| bytes.into_iter().map(u16::from).collect::<Vec<u16>>()),
        Family::Wide => read_units(ctx.process(), ctx.env(), at, Length::Terminated)?,
    };
    let Some(mut units) = read else { return Err(unsupported(api, ShlwapiCase::UnreadablePath)) };
    units.pop();
    Ok(units)
}

/// [`read_any`] のうち、MAX_PATH までの文字列。
///
/// # 契約
/// - 拒む: [`read_any`] の拒むものと、MAX_PATH を超える長さは `Unsupported`
/// - 後: [`read_any`] の答え @test(sake::guests pathgrid::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32) -> Result<Vec<u16>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, at: u32) -> Result<Vec<u16>, End> {
    let units = read_any(ctx, api, family, at)?;
    if units.len() > MAX_PATH {
        return Err(unsupported(api, ShlwapiCase::LongPath));
    }
    Ok(units)
}

/// バッファの変わった単位 (`was` と違う初めから終わりまで) を、ゲストの `at` から書く。
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32, &[u16], &[u16]) -> Result<(), End>)]
fn write_changes(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, at: u32, was: &[u16], now: &[u16]) -> Result<(), End> {
    let differs = |i: usize| was.get(i) != now.get(i);
    let (Some(first), Some(last)) = ((0..now.len()).find(|&i| differs(i)), (0..now.len()).rfind(|&i| differs(i))) else { return Ok(()) };
    let changed = now.get(first..last.saturating_add(1)).ok_or(state("変わった単位の範囲がバッファの外"))?;
    let bytes: Vec<u8> = match family {
        // A の単位はゲストのバイトか規則が足す ASCII の字なので、下のバイトがそのバイト。
        Family::Ansi => changed.iter().map(|&unit| unit.to_le_bytes()[0]).collect(),
        Family::Wide => changed.iter().flat_map(|&unit| unit.to_le_bytes()).collect(),
    };
    let width = match family {
        Family::Ansi => 1u32,
        Family::Wide => 2u32,
    };
    let offset = u32::try_from(first).map_err(|_| unsupported(api, ShlwapiCase::LongPath))?.wrapping_mul(width);
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(at.wrapping_add(offset)), &bytes).or_unsupported(api, ShlwapiCase::UnwritablePath)
}

/// パスの関数の本体: 文字列を読み、規則を施し、変わった単位を書き戻して返り値を作る。
///
/// # 契約
/// - 拒む: NULL の文字列、NULL の拡張子の PathRenameExtension、読めない・書けない文字列と拡張子、MAX_PATH を超える文字列は `Unsupported`。kome の失敗は `End`
/// - 後: [`apply`] の答え (位置は `path` からの単位の数のアドレス、NULL は 0、真偽は 1 と 0、返り値の無い関数は 0) を返し、書き換えたバッファの変わった単位を書く。初めて字を歩く呼び出しは [`begin`] の最後のエラー @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, Op, u32, Option<u32>) -> Result<Reply, End>)]
fn run(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, op: Op, path: u32, ext: Option<u32>) -> Result<Reply, End> {
    if path == 0 {
        return Err(unsupported(api, ShlwapiCase::UnmeasuredNullPath));
    }
    let text = read_text(ctx, api, family, path)?;
    let ext_units = match ext {
        None => Vec::new(),
        Some(0) if matches!(op, Op::AddExtension) => DOT_EXE.to_vec(),
        Some(0) => return Err(unsupported(api, ShlwapiCase::UnmeasuredNullPath)),
        Some(at) => read_text(ctx, api, family, at)?,
    };
    let form = match family {
        Family::Ansi => form(ctx.core().code_page),
        Family::Wide => Form::Wide,
    };
    let error = begin(ctx, api, family, walks(form, op, &text))?;
    let mut buffer = Buffer::new(&text);
    let answer = apply(form, op, &text, &ext_units, &mut buffer);
    let mut was = text.clone();
    was.push(0);
    write_changes(ctx, api, family, path, &was, buffer.units())?;
    let width = match family {
        Family::Ansi => 1u32,
        Family::Wide => 2u32,
    };
    let value = match answer {
        Answer::Flag(flag) => u32::from(flag),
        Answer::Place(None) | Answer::Nothing => 0,
        Answer::Place(Some(place)) => path.wrapping_add(u32::try_from(place).map_err(|_| unsupported(api, ShlwapiCase::LongPath))?.wrapping_mul(width)),
        Answer::Number(number) => number.cast_unsigned(),
    };
    match error {
        Some(error) => ctx.fail(error, value),
        None => Ok(Reply::Return(value)),
    }
}

#[cfg(kani)]
mod proofs;
