//! 資格情報を一つ書き、読み、消す (`CredWrite`・`CredRead`・`CredDelete`)。

use sake_winapi::encoding::Encoding;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{CredentialAt, WordOut};
use sake_winapi::step::{Answer, Halt};

use super::reading::{Shape, Told, arranged, draft};
use super::{DONE, Vault, declined, failed, guest, text, touched};
use crate::store::Named;

/// A 版か W 版の `CredWrite`。
fn write(vault: &mut dyn Vault, chars: Encoding, (credential, flags): (CredentialAt, Number)) -> Result<Answer, Halt> {
    if credential.at().get() == 0 {
        return Ok(failed(WinError::INVALID_PARAMETER));
    }
    let read = draft(vault, chars, credential.at());
    let Some(Some(draft)) = touched(read)? else { return Ok(failed(WinError::INVALID_PARAMETER)) };
    let now = vault.now();
    Ok(match vault.store().write(draft, flags.0, now) {
        Ok(()) => DONE,
        Err(refusal) => declined(refusal),
    })
}

/// `CredWriteA(構造体, 旗)`。
///
/// # 契約
/// - 拒む: 長すぎるか変換できない文字列は `Refused`
/// - 後: 置き場へ書いて最後のエラーを 0 にして TRUE。断れば置き場を変えず、その理由の FALSE。触れない引数は ERROR_INVALID_PARAMETER
///   @test(what_is_written_is_read_back) @test(untouchable_arguments_are_bad_parameters) @test(sake::guests credstore::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_write_a<V: Vault>(mut vault: V, args: (CredentialAt, Number)) -> Result<Answer, Halt> {
    write(&mut vault, Encoding::Ansi, args)
}

/// `CredWriteW`。
///
/// # 契約
/// - 後: 文字列が UTF-16 の [`cred_write_a`] @test(what_is_written_is_read_back) @test(sake::guests credstore::the_default_host_matches_windows)
///
/// # Errors
///
/// [`cred_write_a`] と同じ。
pub fn cred_write_w<V: Vault>(mut vault: V, args: (CredentialAt, Number)) -> Result<Answer, Halt> {
    write(&mut vault, Encoding::Wide, args)
}

/// A 版か W 版の `CredRead`。
fn read(vault: &mut dyn Vault, chars: Encoding, (target, kind, flags, out): (Va, Number, Number, WordOut)) -> Result<Answer, Halt> {
    let target = text(vault, chars, target);
    let target = match touched(target)? {
        Some(target) if out.at().get() != 0 => target,
        Some(_) | None => return Ok(failed(WinError::INVALID_PARAMETER)),
    };
    let told = Told::to(vault, chars);
    let found = match vault.store().read(Named { target: target.as_deref(), kind: kind.0, flags: flags.0 }) {
        Ok(found) => told.rendered(&found)?,
        Err(refusal) => return Ok(declined(refusal)),
    };
    let at = arranged(vault, &[found], Shape::Single)?;
    let given = guest(vault).write(out.at(), &out.encoded(at));
    if touched(given)?.is_some() {
        return Ok(DONE);
    }
    vault.blocks().give(at)?;
    Ok(failed(WinError::INVALID_PARAMETER))
}

/// `CredReadA(名前, 種類, 旗, 受け取り先)`。
///
/// # 契約
/// - 拒む: 長すぎるか変換できない文字列と、ヒープが尽きたものは `Refused`
/// - 後: 新しいブロックの番地を書いて最後のエラーを 0 にして TRUE。断れば受け取り先に触れず FALSE。触れない引数と NULL の受け取り先は
///   ERROR_INVALID_PARAMETER で、ブロックを残さない @test(what_is_written_is_read_back) @test(untouchable_arguments_are_bad_parameters)
///   @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_read_a<V: Vault>(mut vault: V, args: (Va, Number, Number, WordOut)) -> Result<Answer, Halt> {
    read(&mut vault, Encoding::Ansi, args)
}

/// `CredReadW`。
///
/// # 契約
/// - 後: 文字列が UTF-16 の [`cred_read_a`] @test(what_is_written_is_read_back) @test(sake::guests credstore::the_default_host_matches_windows)
///
/// # Errors
///
/// [`cred_read_a`] と同じ。
pub fn cred_read_w<V: Vault>(mut vault: V, args: (Va, Number, Number, WordOut)) -> Result<Answer, Halt> {
    read(&mut vault, Encoding::Wide, args)
}

/// A 版か W 版の `CredDelete`。
fn delete(vault: &mut dyn Vault, chars: Encoding, (target, kind, flags): (Va, Number, Number)) -> Result<Answer, Halt> {
    let target = text(vault, chars, target);
    let Some(target) = touched(target)? else { return Ok(failed(WinError::INVALID_PARAMETER)) };
    Ok(match vault.store().delete(Named { target: target.as_deref(), kind: kind.0, flags: flags.0 }) {
        Ok(()) => DONE,
        Err(refusal) => declined(refusal),
    })
}

/// `CredDeleteA(名前, 種類, 旗)`。
///
/// # 契約
/// - 拒む: 長すぎるか変換できない文字列は `Refused`
/// - 後: 消して最後のエラーを 0 にして TRUE。断れば何も変えず FALSE @test(what_is_written_is_read_back) @test(untouchable_arguments_are_bad_parameters)
///   @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_delete_a<V: Vault>(mut vault: V, args: (Va, Number, Number)) -> Result<Answer, Halt> {
    delete(&mut vault, Encoding::Ansi, args)
}

/// `CredDeleteW`。
///
/// # 契約
/// - 後: 文字列が UTF-16 の [`cred_delete_a`] @test(what_is_written_is_read_back) @test(sake::guests credstore::the_default_host_matches_windows)
///
/// # Errors
///
/// [`cred_delete_a`] と同じ。
pub fn cred_delete_w<V: Vault>(mut vault: V, args: (Va, Number, Number)) -> Result<Answer, Halt> {
    delete(&mut vault, Encoding::Wide, args)
}
