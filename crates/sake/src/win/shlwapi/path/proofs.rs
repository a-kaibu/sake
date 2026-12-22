//! パスの関数の規則 ([`super::rules`]) と初めの呼び出しの状態 ([`super::first_call`]) の性質。Windows 実機との照合は
//! guest/pathgrid.h の格子 (rules/tests.rs と guest の縦断試験)。

use super::rules::{Buffer, Form};
use super::{Answer, Family, FirstCall, Op, apply, first_call};
use crate::run::CodePage;
use crate::win::cases::ShlwapiCase;
use crate::win::error::WinError;

/// 全ての働き (並びは [`Op`] の列挙子の順)。
const OPS: [Op; 24] = [
    Op::RemoveFileSpec,
    Op::FindFileName,
    Op::FindExtension,
    Op::RemoveBackslash,
    Op::AddBackslash,
    Op::StripPath,
    Op::IsRelative,
    Op::IsUnc,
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

/// 長さ 0 から 3 の任意の単位の文字列 (A は 0x00-0xFF、W は全ての単位、終わりの 0 は中に無い) と長さ 0 から 2 の任意の
/// 拡張子に、全ての形の `op` を施しても止まらず、返す位置は文字列の長さ以下 (PathAddBackslash は長さ + 1 以下) で、バッファは文字列と終わりの 0 より短くならず、
/// 文字列の後ろへ書くのは拡張子と `\`・`"` と終わりの 0 の分 (長さ + 拡張子の長さ + 2) まで。証明は働きごとに分ける
/// (全ての働きを一つにすると CI の 300 秒で終わらない)。
fn never_panics(op: Op) {
    let form = match kani::any::<u8>() % 3 {
        0 => Form::Wide,
        1 => Form::Ansi(CodePage::Western),
        _ => Form::Ansi(CodePage::Japanese),
    };
    let wide = matches!(form, Form::Wide);
    let unit = || {
        let raw: u16 = kani::any_where(|&u: &u16| u != 0);
        kani::assume(wide || raw <= 0xFF);
        raw
    };
    // 単位は配列に一度だけ選び、長さごとにその先頭を見る (どの長さの性質も先頭の単位だけで決まるので、範囲は長さごとに
    // 選ぶのと同じ)。長さは決まった値ごとに確かめる。`Vec` に集めた列や記号の長さでは、長さが定数として伝わらず、
    // 繰り返しが展開の上限まで広がる。
    let units: [u16; 3] = [unit(), unit(), unit()];
    let ext_units: [u16; 2] = [unit(), unit()];
    for len in 0..=3usize {
        // 拡張子を読むのは PathAddExtension と PathRenameExtension だけ (他の働きは空の拡張子で同じ)。
        let longest_ext = if matches!(op, Op::AddExtension | Op::RenameExtension) { 2 } else { 0 };
        for ext_len in 0..=longest_ext {
            let (text, ext) = (&units[..len], &ext_units[..ext_len]);
            let mut buffer = Buffer::new(text);
            let answer = apply(form, op, text, ext, &mut buffer);
            if let Answer::Place(Some(place)) = answer {
                // PathAddBackslash は足した `\` の後ろの終わりの 0 を指す (長さ + 1 まで)。
                assert!(place <= text.len() + usize::from(op == Op::AddBackslash));
            }
            if let Answer::Number(number) = answer {
                assert!((-1..26).contains(&number));
            }
            assert!(buffer.units().len() > text.len());
            assert!(buffer.units().len() <= text.len() + ext.len() + 3);
        }
    }
}

/// [`never_panics`] を PathRemoveFileSpec の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_remove_file_spec_never_panics() {
    never_panics(Op::RemoveFileSpec);
}

/// [`never_panics`] を PathFindFileName の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_find_file_name_never_panics() {
    never_panics(Op::FindFileName);
}

/// [`never_panics`] を PathFindExtension の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_find_extension_never_panics() {
    never_panics(Op::FindExtension);
}

/// [`never_panics`] を PathRemoveBackslash の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_remove_backslash_never_panics() {
    never_panics(Op::RemoveBackslash);
}

/// [`never_panics`] を PathAddBackslash の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_add_backslash_never_panics() {
    never_panics(Op::AddBackslash);
}

/// [`never_panics`] を PathStripPath の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_strip_path_never_panics() {
    never_panics(Op::StripPath);
}

/// [`never_panics`] を PathIsRelative の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_relative_never_panics() {
    never_panics(Op::IsRelative);
}

/// [`never_panics`] を PathIsUnc の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_unc_never_panics() {
    never_panics(Op::IsUnc);
}

/// [`never_panics`] を PathIsRoot の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_root_never_panics() {
    never_panics(Op::IsRoot);
}

/// [`never_panics`] を PathStripToRoot の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_strip_to_root_never_panics() {
    never_panics(Op::StripToRoot);
}

/// [`never_panics`] を PathSkipRoot の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_skip_root_never_panics() {
    never_panics(Op::SkipRoot);
}

/// [`never_panics`] を PathFindNextComponent の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_find_next_component_never_panics() {
    never_panics(Op::FindNextComponent);
}

/// [`never_panics`] を PathGetDriveNumber の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_get_drive_number_never_panics() {
    never_panics(Op::GetDriveNumber);
}

/// [`never_panics`] を PathRemoveExtension の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_remove_extension_never_panics() {
    never_panics(Op::RemoveExtension);
}

/// [`never_panics`] を PathUnquoteSpaces の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_unquote_spaces_never_panics() {
    never_panics(Op::UnquoteSpaces);
}

/// [`never_panics`] を PathRemoveBlanks の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_remove_blanks_never_panics() {
    never_panics(Op::RemoveBlanks);
}

/// [`never_panics`] を PathIsFileSpec の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_file_spec_never_panics() {
    never_panics(Op::IsFileSpec);
}

/// [`never_panics`] を PathRemoveArgs の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_remove_args_never_panics() {
    never_panics(Op::RemoveArgs);
}

/// [`never_panics`] を PathGetArgs の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_get_args_never_panics() {
    never_panics(Op::GetArgs);
}

/// [`never_panics`] を PathIsUncServer の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_unc_server_never_panics() {
    never_panics(Op::IsUncServer);
}

/// [`never_panics`] を PathIsUncServerShare の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_is_unc_server_share_never_panics() {
    never_panics(Op::IsUncServerShare);
}

/// [`never_panics`] を PathQuoteSpaces の規則に。
#[kani::proof]
#[kani::unwind(7)]
fn path_quote_spaces_never_panics() {
    never_panics(Op::QuoteSpaces);
}

/// [`never_panics`] を PathAddExtension の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_add_extension_never_panics() {
    never_panics(Op::AddExtension);
}

/// [`never_panics`] を PathRenameExtension の規則に。
#[kani::proof]
#[kani::unwind(5)]
fn path_rename_extension_never_panics() {
    never_panics(Op::RenameExtension);
}

/// 初めの呼び出し: 測った PathRemoveFileSpecA だけが一度だけ ERROR_SXS_KEY_NOT_FOUND にし、W は最後のエラーを変えず、済んだ後は
/// 何も変えず、測っていない初めの A の呼び出しは拒む。
#[kani::proof]
#[kani::unwind(1)]
fn path_first_call() {
    let first = match kani::any::<u8>() % 3 {
        0 => FirstCall::Fresh,
        1 => FirstCall::WideOnly,
        _ => FirstCall::Done,
    };
    let family = if kani::any() { Family::Ansi } else { Family::Wide };
    let op = OPS[usize::from(kani::any::<u8>()) % OPS.len()];
    match first_call(first, family, op) {
        Ok((Some(error), next)) => {
            assert!(error == WinError::SXS_KEY_NOT_FOUND && first == FirstCall::Fresh && family == Family::Ansi && op == Op::RemoveFileSpec);
            assert!(next == FirstCall::Done);
        }
        Ok((None, next)) => {
            assert!(first == FirstCall::Done || family == Family::Wide);
            assert!(next == if first == FirstCall::Done { FirstCall::Done } else { FirstCall::WideOnly });
        }
        Err(case) => {
            assert!(case == ShlwapiCase::UnmeasuredFirstAnsiPathCall && family == Family::Ansi && first != FirstCall::Done);
            assert!(first == FirstCall::WideOnly || op != Op::RemoveFileSpec);
        }
    }
}
