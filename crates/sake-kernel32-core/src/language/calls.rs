//! `VerLanguageNameA`・`W` (kernel32 と version) の処理。
//!
//! 画面の言語は既定の ANSI コードページの地域の言語。Windows 実機との照合は guest/verlang.c の縦断試験。

#[cfg(test)]
mod tests;

use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{english, japanese, narrow, wide};
use crate::codepage::{CodePage, Encoded, cp932, western};

/// `VerLanguageName(言語 ID, 受け取り先, 大きさ)` の引数。
pub type Arguments = (Number, Va, Number);

/// 言語の名前の関数の触る所。
pub trait Languages {
    /// 呼んだプロセスの ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// 言語の名前の表を読み込む。初めての読み込みなら最後のエラーを 0 にする。
    ///
    /// # Errors
    /// 最後のエラーを書けない内部の障害。
    fn load_names(&mut self) -> Result<(), Halt>;

    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
}

/// 呼んだ形 (A か W)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// ANSI コードページのバイト。
    Ansi,
    /// UTF-16 の単位。
    Wide,
}

/// UTF-16 の単位を、コードページ `code_page` の一文字ずつのバイトにする。
fn ansi(code_page: CodePage, units: &[u16]) -> Vec<Encoded> {
    units
        .iter()
        .map(|&unit| match code_page {
            CodePage::Western => western::encode(unit, true),
            CodePage::Japanese => cp932::encode(unit, false),
        })
        .collect()
}

/// 名前を受け取り先に書き、書いた長さを返す。大きさが足りなくて何も書けなければ 0。
fn language_name(state: &mut dyn Languages, form: Form, (id, out, size): Arguments) -> Result<Answer, Halt> {
    let code_page = state.code_page();
    let [low, high, _, _] = id.0.to_le_bytes();
    let id = u16::from_le_bytes([low, high]);
    let name = match code_page {
        CodePage::Western => english(id),
        CodePage::Japanese => japanese(id),
    };
    let units: Vec<u16> = name.encode_utf16().collect();
    state.load_names()?;
    let filled = match form {
        Form::Wide => wide(&units, size.0),
        // 測った名前は ASCII かひらがな・漢字だけで、コードページに無い文字は無い (tests の表の照合)。
        Form::Ansi => narrow(&ansi(code_page, &units), size.0),
    };
    let Some(filled) = filled else { return Ok(Answer::new(0)) };
    state.guest().write(out, &filled.bytes)?;
    Ok(Answer::new(filled.count))
}

/// `VerLanguageNameA(wLang, szLang, cchLang)`。
///
/// # 契約
/// - 後: 受け取り先に書いた長さ (バイト)。大きさ 0 なら何も書かずに 0 @test(a_name_is_written_in_either_form)
///
/// # Errors
/// 受け取り先に書けない。
pub fn ver_language_name_a(state: &mut dyn Languages, args: Arguments) -> Result<Answer, Halt> {
    language_name(state, Form::Ansi, args)
}

/// `VerLanguageNameW(wLang, szLang, cchLang)`。
///
/// # 契約
/// - 後: 受け取り先に書いた長さ (単位)。大きさが 1 以下なら何も書かずに 0 @test(a_name_is_written_in_either_form)
///
/// # Errors
/// 受け取り先に書けない。
pub fn ver_language_name_w(state: &mut dyn Languages, args: Arguments) -> Result<Answer, Halt> {
    language_name(state, Form::Wide, args)
}
