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
/// 拡張子に、全ての形の全ての働きを施しても止まらず、返す位置は文字列の長さ以下で、バッファは文字列と終わりの 0 より
/// 短くならず、文字列の後ろへ書くのは拡張子と `\`・`"` と終わりの 0 の分 (長さ + 拡張子の長さ + 2) まで。
#[kani::proof]
#[kani::unwind(10)]
fn path_rules_never_panic() {
    let len: usize = kani::any_where(|&n| n <= 3);
    let ext_len: usize = kani::any_where(|&n| n <= 2);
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
    let text: Vec<u16> = (0..len).map(|_| unit()).collect();
    let ext: Vec<u16> = (0..ext_len).map(|_| unit()).collect();
    let op = OPS[usize::from(kani::any::<u8>()) % OPS.len()];
    let mut buffer = Buffer::new(&text);
    let answer = apply(form, op, &text, &ext, &mut buffer);
    if let Answer::Place(Some(place)) = answer {
        assert!(place <= text.len());
    }
    if let Answer::Number(number) = answer {
        assert!((-1..26).contains(&number));
    }
    assert!(buffer.units().len() > text.len());
    assert!(buffer.units().len() <= text.len() + ext.len() + 3);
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
