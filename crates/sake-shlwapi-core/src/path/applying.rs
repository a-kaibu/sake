//! 関数の番号と引数から規則を一つ選んで通す。

use super::*;

/// 関数の働き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// PathRemoveFileSpec。
    RemoveFileSpec,
    /// PathFindFileName。
    FindFileName,
    /// PathFindExtension。
    FindExtension,
    /// PathRemoveBackslash。
    RemoveBackslash,
    /// PathAddBackslash。
    AddBackslash,
    /// PathStripPath。
    StripPath,
    /// PathIsRelative。
    IsRelative,
    /// PathIsUNC。
    IsUnc,
    /// PathIsNetworkPath。ネットワークドライブの無い機械では、A も W の形で見た PathIsUNC と同じ。
    IsNetworkPath,
    /// PathIsRoot。
    IsRoot,
    /// PathStripToRoot。
    StripToRoot,
    /// PathSkipRoot。
    SkipRoot,
    /// PathFindNextComponent。
    FindNextComponent,
    /// PathGetDriveNumber。
    GetDriveNumber,
    /// PathRemoveExtension。
    RemoveExtension,
    /// PathUnquoteSpaces。
    UnquoteSpaces,
    /// PathRemoveBlanks。
    RemoveBlanks,
    /// PathIsFileSpec。
    IsFileSpec,
    /// PathRemoveArgs。
    RemoveArgs,
    /// PathGetArgs。
    GetArgs,
    /// PathIsUNCServer。
    IsUncServer,
    /// PathIsUNCServerShare。
    IsUncServerShare,
    /// PathQuoteSpaces。
    QuoteSpaces,
    /// PathAddExtension。
    AddExtension,
    /// PathRenameExtension。
    RenameExtension,
}

impl Op {
    /// 全ての働き (並びは列挙子の順)。
    pub const ALL: [Op; 25] = [
        Op::RemoveFileSpec,
        Op::FindFileName,
        Op::FindExtension,
        Op::RemoveBackslash,
        Op::AddBackslash,
        Op::StripPath,
        Op::IsRelative,
        Op::IsUnc,
        Op::IsNetworkPath,
        Op::IsRoot,
        Op::StripToRoot,
        Op::SkipRoot,
        Op::FindNextComponent,
        Op::GetDriveNumber,
        Op::RemoveExtension,
        Op::UnquoteSpaces,
        Op::RemoveBlanks,
        Op::IsFileSpec,
        Op::RemoveArgs,
        Op::GetArgs,
        Op::IsUncServer,
        Op::IsUncServerShare,
        Op::QuoteSpaces,
        Op::AddExtension,
        Op::RenameExtension,
    ];
}

/// 規則の答え (返り値の形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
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
pub const DOT_EXE: [u16; 4] = [0x2E, 0x65, 0x78, 0x65];

/// 働き `op` を文字列 `text` (終わりの 0 を含めない) に施す。
///
/// # 契約
/// - 後: [`rules`] の該当する関数の答えと、書き換えたバッファ @test(sake-shlwapi-core::path::calls tests::the_rules_match_the_windows_grids) @kani(path_remove_file_spec_never_panics) @kani(path_add_extension_never_panics)
#[must_use]
pub fn apply(form: Form, op: Op, text: &[u16], ext: &[u16], buffer: &mut Buffer) -> Answer {
    match op {
        Op::RemoveFileSpec => Answer::Flag(remove_file_spec(form, text, buffer)),
        Op::FindFileName => Answer::Place(Some(find_file_name(form, text))),
        Op::FindExtension => Answer::Place(Some(find_extension(form, text))),
        Op::RemoveBackslash => Answer::Place(Some(remove_backslash(form, text, buffer))),
        Op::AddBackslash => Answer::Place(add_backslash(form, text, buffer)),
        Op::StripPath => {
            strip_path(form, text, buffer);
            Answer::Nothing
        }
        Op::IsRelative => Answer::Flag(is_relative(text)),
        Op::IsUnc => Answer::Flag(is_unc(form, text)),
        Op::IsNetworkPath => Answer::Flag(is_unc(Form::Wide, text)),
        Op::IsRoot => Answer::Flag(is_root(form, text)),
        Op::StripToRoot => Answer::Flag(strip_to_root(form, text, buffer)),
        Op::SkipRoot => Answer::Place(skip_root(form, text)),
        Op::FindNextComponent => Answer::Place(find_next_component(form, text)),
        Op::GetDriveNumber => Answer::Number(drive_number(form, text)),
        Op::RemoveExtension => {
            remove_extension(form, text, buffer);
            Answer::Nothing
        }
        Op::UnquoteSpaces => Answer::Flag(unquote_spaces(text, buffer)),
        Op::RemoveBlanks => {
            remove_blanks(text, buffer);
            Answer::Nothing
        }
        Op::IsFileSpec => Answer::Flag(is_file_spec(form, text)),
        Op::RemoveArgs => {
            remove_args(form, text, buffer);
            Answer::Nothing
        }
        Op::GetArgs => Answer::Place(Some(get_args(form, text))),
        Op::IsUncServer => Answer::Flag(is_unc_server(form, text)),
        Op::IsUncServerShare => Answer::Flag(is_unc_server_share(form, text)),
        Op::QuoteSpaces => Answer::Flag(quote_spaces(form, text, buffer)),
        Op::AddExtension => Answer::Flag(add_extension(form, text, ext, buffer)),
        Op::RenameExtension => Answer::Flag(rename_extension(form, text, ext, buffer)),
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
/// - 後: 上の決まりで字を歩くなら真 @test(sake::guests japan::pathwarm::the_japanese_host_matches_windows) @kani(path_first_call)
#[must_use]
pub fn walks(form: Form, op: Op, text: &[u16]) -> bool {
    let Some(&head) = text.first() else { return false };
    match op {
        Op::IsRelative | Op::IsUnc | Op::IsNetworkPath | Op::GetDriveNumber | Op::UnquoteSpaces => false,
        Op::IsRoot | Op::SkipRoot | Op::IsUncServer | Op::IsUncServerShare => text.len() > 2 && is_unc(form, text),
        Op::StripToRoot => strip_to_root(form, text, &mut Buffer::new(text)),
        Op::FindNextComponent => head != BACKSLASH,
        Op::IsFileSpec => head != BACKSLASH && head != COLON,
        Op::QuoteSpaces => head != SPACE,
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
