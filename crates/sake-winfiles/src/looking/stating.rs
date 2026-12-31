//! `GetFileAttributesExA`・`GetFileAttributesExW` (guest/attrex.golden)。

#[cfg(test)]
mod tests;

use sake_host::{HostPath, StorageError};
use sake_winapi::encoding::Encoding;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::look;
use crate::files::Files;
use crate::info::layout::{attribute_data, bytes_of};
use crate::marking::Marking;
use crate::volume::Kind;

/// 属性と長さと時刻を調べる関数の触る所。
pub trait Stating: Marking {
    /// 開いているファイルの表。
    fn table(&mut self) -> &mut Files;
    /// 今のファイルの時刻 (FILETIME)。
    fn clock(&mut self) -> u64;
    /// 記憶域で開いたファイルの長さ。
    ///
    /// # Errors
    /// 記憶域の失敗。
    fn stored_length(&mut self, path: &HostPath) -> Result<u64, StorageError>;
}

/// GetFileExInfoStandard。
const STANDARD: u32 = 0;
const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// `GetFileAttributesEx` の共通の手順。
fn attributes_ex(state: &mut dyn Stating, chars: Encoding, (name, level, out): (Va, Number, Va)) -> Result<Answer, Halt> {
    if level.0 != STANDARD {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    if name.get() == 0 {
        return Ok(Answer::fail(WinError::PATH_NOT_FOUND, FALSE));
    }
    let seen = match look(state, name, chars)? {
        Ok(seen) => seen,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let folded = seen.path.folded();
    let len = match seen.kind {
        Kind::File => match state.table().known_length(&folded) {
            Some(len) => len,
            None => state.stored_length(&seen.path).map_err(Halt::Storage)?,
        },
        Kind::Directory => 0,
    };
    let now = state.clock();
    let stamp = state.table().stamp(&folded, now);
    state.guest().write(out, &bytes_of(&attribute_data(seen.attributes, stamp, len)))?;
    Ok(Answer::new(TRUE))
}

/// `GetFileAttributesExA(名前, 情報の水準, 構造)`。
///
/// # 契約
/// - 後: 属性・時刻・長さの 36 バイトを書いて TRUE。水準が 0 でなければ ERROR_INVALID_PARAMETER、NULL の名前は ERROR_PATH_NOT_FOUND、無いか名前の誤りはそのエラー @test(a_file_reports_its_length_and_attributes) @test(sake::guests attrex::the_default_host_matches_windows)
///
/// # Errors
/// [`look`] の拒むもの、記憶域の失敗、書けない構造。
pub fn get_file_attributes_ex_a(state: &mut dyn Stating, args: (Va, Number, Va)) -> Result<Answer, Halt> {
    attributes_ex(state, Encoding::Ansi, args)
}

/// `GetFileAttributesExW(名前, 情報の水準, 構造)`。
///
/// # 契約
/// - 後: UTF-16 の名前の [`get_file_attributes_ex_a`] @test(a_file_reports_its_length_and_attributes) @test(sake::guests widefiles::the_default_host_matches_windows)
///
/// # Errors
/// [`get_file_attributes_ex_a`] と同じ。
pub fn get_file_attributes_ex_w(state: &mut dyn Stating, args: (Va, Number, Va)) -> Result<Answer, Halt> {
    attributes_ex(state, Encoding::Wide, args)
}
