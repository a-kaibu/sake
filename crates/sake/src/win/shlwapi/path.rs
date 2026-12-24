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

pub(super) mod join;
mod rules;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::ShlwapiCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::codepage::{Length, read_bytes, read_units};

use super::Shlwapi;
use self::rules::{Buffer, Form};

/// パスの関数。
pub static APIS: [Api; 48] = [
    api!(Shlwapi, "PathRemoveFileSpecA", typed path_remove_file_spec_a),
    api!(Shlwapi, "PathRemoveFileSpecW", typed path_remove_file_spec_w),
    api!(Shlwapi, "PathFindFileNameA", typed path_find_file_name_a),
    api!(Shlwapi, "PathFindFileNameW", typed path_find_file_name_w),
    api!(Shlwapi, "PathFindExtensionA", typed path_find_extension_a),
    api!(Shlwapi, "PathFindExtensionW", typed path_find_extension_w),
    api!(Shlwapi, "PathRemoveBackslashA", typed path_remove_backslash_a),
    api!(Shlwapi, "PathRemoveBackslashW", typed path_remove_backslash_w),
    api!(Shlwapi, "PathAddBackslashA", typed path_add_backslash_a),
    api!(Shlwapi, "PathAddBackslashW", typed path_add_backslash_w),
    api!(Shlwapi, "PathStripPathA", typed path_strip_path_a),
    api!(Shlwapi, "PathStripPathW", typed path_strip_path_w),
    api!(Shlwapi, "PathIsRelativeA", typed path_is_relative_a),
    api!(Shlwapi, "PathIsRelativeW", typed path_is_relative_w),
    api!(Shlwapi, "PathIsUNCA", typed path_is_unc_a),
    api!(Shlwapi, "PathIsUNCW", typed path_is_unc_w),
    api!(Shlwapi, "PathIsRootA", typed path_is_root_a),
    api!(Shlwapi, "PathIsRootW", typed path_is_root_w),
    api!(Shlwapi, "PathStripToRootA", typed path_strip_to_root_a),
    api!(Shlwapi, "PathStripToRootW", typed path_strip_to_root_w),
    api!(Shlwapi, "PathSkipRootA", typed path_skip_root_a),
    api!(Shlwapi, "PathSkipRootW", typed path_skip_root_w),
    api!(Shlwapi, "PathFindNextComponentA", typed path_find_next_component_a),
    api!(Shlwapi, "PathFindNextComponentW", typed path_find_next_component_w),
    api!(Shlwapi, "PathGetDriveNumberA", typed path_get_drive_number_a),
    api!(Shlwapi, "PathGetDriveNumberW", typed path_get_drive_number_w),
    api!(Shlwapi, "PathRemoveExtensionA", typed path_remove_extension_a),
    api!(Shlwapi, "PathRemoveExtensionW", typed path_remove_extension_w),
    api!(Shlwapi, "PathUnquoteSpacesA", typed path_unquote_spaces_a),
    api!(Shlwapi, "PathUnquoteSpacesW", typed path_unquote_spaces_w),
    api!(Shlwapi, "PathRemoveBlanksA", typed path_remove_blanks_a),
    api!(Shlwapi, "PathRemoveBlanksW", typed path_remove_blanks_w),
    api!(Shlwapi, "PathIsFileSpecA", typed path_is_file_spec_a),
    api!(Shlwapi, "PathIsFileSpecW", typed path_is_file_spec_w),
    api!(Shlwapi, "PathRemoveArgsA", typed path_remove_args_a),
    api!(Shlwapi, "PathRemoveArgsW", typed path_remove_args_w),
    api!(Shlwapi, "PathGetArgsA", typed path_get_args_a),
    api!(Shlwapi, "PathGetArgsW", typed path_get_args_w),
    api!(Shlwapi, "PathIsUNCServerA", typed path_is_unc_server_a),
    api!(Shlwapi, "PathIsUNCServerW", typed path_is_unc_server_w),
    api!(Shlwapi, "PathIsUNCServerShareA", typed path_is_unc_server_share_a),
    api!(Shlwapi, "PathIsUNCServerShareW", typed path_is_unc_server_share_w),
    api!(Shlwapi, "PathQuoteSpacesA", typed path_quote_spaces_a),
    api!(Shlwapi, "PathQuoteSpacesW", typed path_quote_spaces_w),
    api!(Shlwapi, "PathAddExtensionA", typed path_add_extension_a),
    api!(Shlwapi, "PathAddExtensionW", typed path_add_extension_w),
    api!(Shlwapi, "PathRenameExtensionA", typed path_rename_extension_a),
    api!(Shlwapi, "PathRenameExtensionW", typed path_rename_extension_w),
];

/// 文字列の族。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// A の関数 (既定の ANSI コードページのバイト)。
    Ansi,
    /// W の関数 (UTF-16 の単位)。
    Wide,
}

/// 関数の働き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    RemoveFileSpec,
    FindFileName,
    FindExtension,
    RemoveBackslash,
    AddBackslash,
    StripPath,
    IsRelative,
    IsUnc,
    IsRoot,
    StripToRoot,
    SkipRoot,
    FindNextComponent,
    GetDriveNumber,
    RemoveExtension,
    UnquoteSpaces,
    RemoveBlanks,
    IsFileSpec,
    RemoveArgs,
    GetArgs,
    IsUncServer,
    IsUncServerShare,
    QuoteSpaces,
    AddExtension,
    RenameExtension,
}

/// 規則の答え (返り値の形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// 真偽。
    Flag(bool),
    /// 文字列の初めからの単位の数の位置 (`None` は NULL)。
    Place(Option<usize>),
    /// 整数 (PathGetDriveNumber)。
    Number(i32),
    /// 返り値の無い関数。
    Nothing,
}

/// PathAddExtension の NULL の拡張子 (`.exe`、guest/pathgrid.h の ae)。
const DOT_EXE: [u16; 4] = [0x2E, 0x65, 0x78, 0x65];

/// 働き `op` を文字列 `text` (終わりの 0 を含めない) に施す。
///
/// # 契約
/// - 変える: buffer
/// - 後: [`rules`] の該当する関数の答えと、書き換えたバッファ @test(sake win::shlwapi::path::rules::tests::the_rules_match_the_windows_grids) @kani(path_remove_file_spec_never_panics) @kani(path_add_extension_never_panics)
///
/// 篩型で絞らない: 文字列はどの長さでも (規則に渡すだけ)
#[flux_rs::spec(fn(Form, Op, &[u16], &[u16], &mut Buffer) -> Answer)]
fn apply(form: Form, op: Op, text: &[u16], ext: &[u16], buffer: &mut Buffer) -> Answer {
    match op {
        Op::RemoveFileSpec => Answer::Flag(rules::remove_file_spec(form, text, buffer)),
        Op::FindFileName => Answer::Place(Some(rules::find_file_name(form, text))),
        Op::FindExtension => Answer::Place(Some(rules::find_extension(form, text))),
        Op::RemoveBackslash => Answer::Place(Some(rules::remove_backslash(form, text, buffer))),
        Op::AddBackslash => Answer::Place(rules::add_backslash(form, text, buffer)),
        Op::StripPath => {
            rules::strip_path(form, text, buffer);
            Answer::Nothing
        }
        Op::IsRelative => Answer::Flag(rules::is_relative(text)),
        Op::IsUnc => Answer::Flag(rules::is_unc(form, text)),
        Op::IsRoot => Answer::Flag(rules::is_root(form, text)),
        Op::StripToRoot => Answer::Flag(rules::strip_to_root(form, text, buffer)),
        Op::SkipRoot => Answer::Place(rules::skip_root(form, text)),
        Op::FindNextComponent => Answer::Place(rules::find_next_component(form, text)),
        Op::GetDriveNumber => Answer::Number(rules::drive_number(form, text)),
        Op::RemoveExtension => {
            rules::remove_extension(form, text, buffer);
            Answer::Nothing
        }
        Op::UnquoteSpaces => Answer::Flag(rules::unquote_spaces(text, buffer)),
        Op::RemoveBlanks => {
            rules::remove_blanks(text, buffer);
            Answer::Nothing
        }
        Op::IsFileSpec => Answer::Flag(rules::is_file_spec(form, text)),
        Op::RemoveArgs => {
            rules::remove_args(form, text, buffer);
            Answer::Nothing
        }
        Op::GetArgs => Answer::Place(Some(rules::get_args(form, text))),
        Op::IsUncServer => Answer::Flag(rules::is_unc_server(form, text)),
        Op::IsUncServerShare => Answer::Flag(rules::is_unc_server_share(form, text)),
        Op::QuoteSpaces => Answer::Flag(rules::quote_spaces(form, text, buffer)),
        Op::AddExtension => Answer::Flag(rules::add_extension(form, text, ext, buffer)),
        Op::RenameExtension => Answer::Flag(rules::rename_extension(form, text, ext, buffer)),
    }
}

/// A の働き `op` が文字列 `text` の字を歩くか (user32 がまだ読み込まれていなければ、ここで読み込まれて最後のエラーが ERROR_SXS_KEY_NOT_FOUND になる)。
///
/// 日本語版の Windows 実機 (guest/pathwarm.golden: 27 個の関数と 25 個の文字列の組ごとに、新しいプロセスで一度呼んだ) で測った決まり:
/// 空の文字列では歩かない。根を調べる四つは `\\名前` のときだけ、PathStripToRoot は根があるときだけ、PathFindNextComponent は初めが
/// `\` でないとき、PathIsFileSpec は初めが `\` でも `:` でもないとき、PathQuoteSpaces は初めが空白でないときに歩く。PathIsRelative・
/// PathIsUNC・PathGetDriveNumber・PathUnquoteSpaces は歩かない。
///
/// # 契約
/// - 後: 上の決まりで字を歩くなら真 @test(sake::guests pathwarm_matches_japanese_windows) @kani(path_first_call)
///
/// 篩型で絞らない: 文字列はどの長さでも (先頭を見るだけ)
fn walks(form: Form, op: Op, text: &[u16]) -> bool {
    let Some(&head) = text.first() else { return false };
    match op {
        Op::IsRelative | Op::IsUnc | Op::GetDriveNumber | Op::UnquoteSpaces => false,
        Op::IsRoot | Op::SkipRoot | Op::IsUncServer | Op::IsUncServerShare => text.len() > 2 && rules::is_unc(form, text),
        Op::StripToRoot => rules::strip_to_root(form, text, &mut Buffer::new(text)),
        Op::FindNextComponent => head != rules::BACKSLASH,
        Op::IsFileSpec => head != rules::BACKSLASH && head != rules::COLON,
        Op::QuoteSpaces => head != rules::SPACE,
        Op::RemoveFileSpec
        | Op::FindFileName
        | Op::FindExtension
        | Op::RemoveBackslash
        | Op::AddBackslash
        | Op::StripPath
        | Op::RemoveExtension
        | Op::RemoveBlanks
        | Op::RemoveArgs
        | Op::GetArgs
        | Op::AddExtension
        | Op::RenameExtension => true,
    }
}

/// 族 `family` の関数 `api` が字を歩いた (`walked`) 後の最後のエラー。A の関数は、字を歩くために user32 を遅れて読み込む。
///
/// # 契約
/// - 拒む: [`needs::walk_characters`] の拒むもの
/// - 後: A の関数が歩いて、user32 がまだ読み込まれていなかったなら ERROR_SXS_KEY_NOT_FOUND、他は `None`。A の関数が歩けば user32 は読み込まれている @test(sake::guests pathwarm_matches_japanese_windows) @test(sake::guests pathgrid_matches_japanese_windows) @test(sake::guests delaymods::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`super::needs::walk_characters`] の失敗
///
/// 篩型で絞らない: 列挙子を写すだけ
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, bool) -> Result<Option<WinError>, End>)]
fn begin(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, walked: bool) -> Result<Option<WinError>, End> {
    if family == Family::Ansi && walked { super::needs::walk_characters(ctx, api) } else { Ok(None) }
}

/// ゲストの文字列 `at` (終わりの 0 まで) を単位の列で読む (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: 読めなければ `Unsupported`。kome の失敗は `End`
/// - 後: 終わりの 0 の前までの単位 (A はバイトを単位にする) @test(sake::guests pathgrid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32) -> Result<Vec<u16>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, at: u32) -> Result<Vec<u16>, End> {
    let units = read_any(ctx, api, family, at)?;
    if units.len() > rules::MAX_PATH {
        return Err(unsupported(api, ShlwapiCase::LongPath));
    }
    Ok(units)
}

/// バッファの変わった単位 (`was` と違う初めから終わりまで) を、ゲストの `at` から書く。
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, Family, u32, &[u16], &[u16]) -> Result<(), End>)]
fn write_changes(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, family: Family, at: u32, was: &[u16], now: &[u16]) -> Result<(), End> {
    let differs = |i: usize| was.get(i) != now.get(i);
    let Some(first) = (0..now.len()).find(|&i| differs(i)) else { return Ok(()) };
    let last = (0..now.len()).rev().find(|&i| differs(i)).unwrap_or(first);
    let changed = now.get(first..last.saturating_add(1)).unwrap_or_default();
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
        Family::Ansi => Form::Ansi(ctx.core().code_page),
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

/// PathRemoveFileSpecA (最後の部分を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveFileSpec` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_remove_file_spec_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveFileSpecA", Family::Ansi, Op::RemoveFileSpec, path.get(), None)
}

/// PathRemoveFileSpecW (最後の部分を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveFileSpec` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_remove_file_spec_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveFileSpecW", Family::Wide, Op::RemoveFileSpec, path.get(), None)
}

/// PathFindFileNameA (ファイルの名前の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindFileName` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_find_file_name_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindFileNameA", Family::Ansi, Op::FindFileName, path.get(), None)
}

/// PathFindFileNameW (ファイルの名前の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindFileName` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_find_file_name_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindFileNameW", Family::Wide, Op::FindFileName, path.get(), None)
}

/// PathFindExtensionA (拡張子の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindExtension` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_find_extension_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindExtensionA", Family::Ansi, Op::FindExtension, path.get(), None)
}

/// PathFindExtensionW (拡張子の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindExtension` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_find_extension_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindExtensionW", Family::Wide, Op::FindExtension, path.get(), None)
}

/// PathRemoveBackslashA (最後の `\` を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveBackslash` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_remove_backslash_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveBackslashA", Family::Ansi, Op::RemoveBackslash, path.get(), None)
}

/// PathRemoveBackslashW (最後の `\` を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveBackslash` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_remove_backslash_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveBackslashW", Family::Wide, Op::RemoveBackslash, path.get(), None)
}

/// PathAddBackslashA (`\` を足す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::AddBackslash` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_add_backslash_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathAddBackslashA", Family::Ansi, Op::AddBackslash, path.get(), None)
}

/// PathAddBackslashW (`\` を足す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::AddBackslash` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_add_backslash_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathAddBackslashW", Family::Wide, Op::AddBackslash, path.get(), None)
}

/// PathStripPathA (ファイルの名前だけを残す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::StripPath` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_strip_path_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathStripPathA", Family::Ansi, Op::StripPath, path.get(), None)
}

/// PathStripPathW (ファイルの名前だけを残す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::StripPath` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_strip_path_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathStripPathW", Family::Wide, Op::StripPath, path.get(), None)
}

/// PathIsRelativeA (相対のパスか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsRelative` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_relative_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsRelativeA", Family::Ansi, Op::IsRelative, path.get(), None)
}

/// PathIsRelativeW (相対のパスか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsRelative` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_relative_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsRelativeW", Family::Wide, Op::IsRelative, path.get(), None)
}

/// PathIsUNCA (UNC のパスか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUnc` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_unc_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCA", Family::Ansi, Op::IsUnc, path.get(), None)
}

/// PathIsUNCW (UNC のパスか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUnc` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_unc_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCW", Family::Wide, Op::IsUnc, path.get(), None)
}

/// PathIsRootA (根だけか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsRoot` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_root_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsRootA", Family::Ansi, Op::IsRoot, path.get(), None)
}

/// PathIsRootW (根だけか)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsRoot` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_root_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsRootW", Family::Wide, Op::IsRoot, path.get(), None)
}

/// PathStripToRootA (根だけを残す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::StripToRoot` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_strip_to_root_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathStripToRootA", Family::Ansi, Op::StripToRoot, path.get(), None)
}

/// PathStripToRootW (根だけを残す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::StripToRoot` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_strip_to_root_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathStripToRootW", Family::Wide, Op::StripToRoot, path.get(), None)
}

/// PathSkipRootA (根の後ろの位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::SkipRoot` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_skip_root_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathSkipRootA", Family::Ansi, Op::SkipRoot, path.get(), None)
}

/// PathSkipRootW (根の後ろの位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::SkipRoot` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_skip_root_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathSkipRootW", Family::Wide, Op::SkipRoot, path.get(), None)
}

/// PathFindNextComponentA (次の部分の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindNextComponent` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_find_next_component_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindNextComponentA", Family::Ansi, Op::FindNextComponent, path.get(), None)
}

/// PathFindNextComponentW (次の部分の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::FindNextComponent` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_find_next_component_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathFindNextComponentW", Family::Wide, Op::FindNextComponent, path.get(), None)
}

/// PathGetDriveNumberA (ドライブの番号)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::GetDriveNumber` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_get_drive_number_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathGetDriveNumberA", Family::Ansi, Op::GetDriveNumber, path.get(), None)
}

/// PathGetDriveNumberW (ドライブの番号)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::GetDriveNumber` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_get_drive_number_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathGetDriveNumberW", Family::Wide, Op::GetDriveNumber, path.get(), None)
}

/// PathRemoveExtensionA (拡張子を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveExtension` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_remove_extension_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveExtensionA", Family::Ansi, Op::RemoveExtension, path.get(), None)
}

/// PathRemoveExtensionW (拡張子を消す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveExtension` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_remove_extension_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveExtensionW", Family::Wide, Op::RemoveExtension, path.get(), None)
}

/// PathUnquoteSpacesA (両端の `"` を外す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::UnquoteSpaces` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_unquote_spaces_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathUnquoteSpacesA", Family::Ansi, Op::UnquoteSpaces, path.get(), None)
}

/// PathUnquoteSpacesW (両端の `"` を外す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::UnquoteSpaces` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_unquote_spaces_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathUnquoteSpacesW", Family::Wide, Op::UnquoteSpaces, path.get(), None)
}

/// PathRemoveBlanksA (前後の空白を除く)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveBlanks` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_remove_blanks_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveBlanksA", Family::Ansi, Op::RemoveBlanks, path.get(), None)
}

/// PathRemoveBlanksW (前後の空白を除く)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveBlanks` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_remove_blanks_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveBlanksW", Family::Wide, Op::RemoveBlanks, path.get(), None)
}

/// PathIsFileSpecA (区切りの無い名前か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsFileSpec` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_file_spec_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsFileSpecA", Family::Ansi, Op::IsFileSpec, path.get(), None)
}

/// PathIsFileSpecW (区切りの無い名前か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsFileSpec` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_file_spec_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsFileSpecW", Family::Wide, Op::IsFileSpec, path.get(), None)
}

/// PathRemoveArgsA (引数を除く)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveArgs` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_remove_args_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveArgsA", Family::Ansi, Op::RemoveArgs, path.get(), None)
}

/// PathRemoveArgsW (引数を除く)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RemoveArgs` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_remove_args_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathRemoveArgsW", Family::Wide, Op::RemoveArgs, path.get(), None)
}

/// PathGetArgsA (引数の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::GetArgs` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_get_args_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathGetArgsA", Family::Ansi, Op::GetArgs, path.get(), None)
}

/// PathGetArgsW (引数の位置)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::GetArgs` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_get_args_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathGetArgsW", Family::Wide, Op::GetArgs, path.get(), None)
}

/// PathIsUNCServerA (`\\server` か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUncServer` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_unc_server_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCServerA", Family::Ansi, Op::IsUncServer, path.get(), None)
}

/// PathIsUNCServerW (`\\server` か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUncServer` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_unc_server_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCServerW", Family::Wide, Op::IsUncServer, path.get(), None)
}

/// PathIsUNCServerShareA (`\\server\share` か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUncServerShare` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_unc_server_share_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCServerShareA", Family::Ansi, Op::IsUncServerShare, path.get(), None)
}

/// PathIsUNCServerShareW (`\\server\share` か)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::IsUncServerShare` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_is_unc_server_share_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathIsUNCServerShareW", Family::Wide, Op::IsUncServerShare, path.get(), None)
}

/// PathQuoteSpacesA (空白があれば `"` で囲む)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::QuoteSpaces` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_quote_spaces_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathQuoteSpacesA", Family::Ansi, Op::QuoteSpaces, path.get(), None)
}

/// PathQuoteSpacesW (空白があれば `"` で囲む)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::QuoteSpaces` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn path_quote_spaces_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path,): (Va,)) -> Result<Reply, End> {
    run(ctx, "PathQuoteSpacesW", Family::Wide, Op::QuoteSpaces, path.get(), None)
}

/// PathAddExtensionA (拡張子が無ければ足す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::AddExtension` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn path_add_extension_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path, ext): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "PathAddExtensionA", Family::Ansi, Op::AddExtension, path.get(), Some(ext.get()))
}

/// PathAddExtensionW (拡張子が無ければ足す)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::AddExtension` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn path_add_extension_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path, ext): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "PathAddExtensionW", Family::Wide, Op::AddExtension, path.get(), Some(ext.get()))
}

/// PathRenameExtensionA (拡張子を替える)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RenameExtension` @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgrid_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn path_rename_extension_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (path, ext): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "PathRenameExtensionA", Family::Ansi, Op::RenameExtension, path.get(), Some(ext.get()))
}

/// PathRenameExtensionW (拡張子を替える)。
///
/// # 契約
/// - 拒む: [`run`] の拒む使い方は `Unsupported`
/// - 後: [`run`] の `Op::RenameExtension` @test(sake::guests pathgridw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`run`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn path_rename_extension_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (path, ext): (Va, Va)) -> Result<Reply, End> {
    run(ctx, "PathRenameExtensionW", Family::Wide, Op::RenameExtension, path.get(), Some(ext.get()))
}
