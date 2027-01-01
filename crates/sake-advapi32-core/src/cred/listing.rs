//! 資格情報を並べて返す (`CredEnumerate`・`CredReadDomainCredentials`)。

use sake_winapi::encoding::Encoding;
use sake_core::end::Broken;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{TargetInformationAt, WordOut};
use sake_winapi::step::{Answer, Halt};

use super::reading::{Shape, Told, arranged};
use super::{DONE, Vault, declined, failed, guest, pointer, text, touched};
use crate::store::image::Credential;
use crate::store::{Found, Refusal};

/// 数と表の受け取り先へ 0 を書く。実機はほかの引数を調べる前に書き、書けなければ例外になる
/// (guest/rawptr.golden の CredEnumerateW.count・CredReadDomainCredentialsW.count)。
fn clear(vault: &mut dyn Vault, (count, out): (Va, WordOut)) -> Result<(), Halt> {
    guest(vault).write_words(count, &[0])?;
    guest(vault).write(out.at(), &out.encoded(0))
}

/// 引いた資格情報の並びを、並べる形にする。
fn rendered(told: Told, found: Result<Vec<Found<'_>>, Refusal>) -> Result<Result<Vec<Credential>, Refusal>, Halt> {
    let found = match found {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut list = Vec::with_capacity(found.len());
    for one in &found {
        list.push(told.rendered(one)?);
    }
    Ok(Ok(list))
}

/// 引いた並びをブロックに置き、数と表の番地を書いて最後のエラーを 0 にして TRUE。断れば FALSE。
fn answer(vault: &mut dyn Vault, list: Result<Vec<Credential>, Refusal>, (count, out): (Va, WordOut)) -> Result<Answer, Halt> {
    let list = match list {
        Ok(list) => list,
        Err(refusal) => return Ok(declined(refusal)),
    };
    let number = sake_num::len32(list.len()).ok_or(Halt::Broken(Broken::State("数えられない数の資格情報")))?;
    let at = arranged(vault, &list, Shape::Table)?;
    guest(vault).write_words(count, &[number])?;
    guest(vault).write(out.at(), &out.encoded(at))?;
    Ok(DONE)
}

/// A 版か W 版の `CredEnumerate`。
fn enumerate(vault: &mut dyn Vault, chars: Encoding, (filter, flags, count, out): (Va, Number, Va, WordOut)) -> Result<Answer, Halt> {
    clear(vault, (count, out))?;
    let filter = text(vault, chars, filter);
    let Some(filter) = touched(filter)? else { return Ok(failed(WinError::INVALID_PARAMETER)) };
    let told = Told::to(vault, chars);
    let list = rendered(told, vault.store().enumerate(filter.as_deref(), flags.0))?;
    answer(vault, list, (count, out))
}

/// `CredEnumerateA(絞り込み, 旗, 数, 表)`。
///
/// # 契約
/// - 拒む: 触れない受け取り先は `Fault`、長すぎるか変換できない文字列とヒープが尽きたものは `Refused`
/// - 後: 受け取り先へ 0 を書いてから引き、一つ以上あれば数と表の番地を書いて最後のエラーを 0 にして TRUE、断れば FALSE。触れない
///   絞り込みは ERROR_INVALID_PARAMETER @test(every_written_credential_is_listed) @test(sake::guests credstore::the_default_host_matches_windows)
///   @test(sake::guests rawptr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_enumerate_a<V: Vault>(mut vault: V, args: (Va, Number, Va, WordOut)) -> Result<Answer, Halt> {
    enumerate(&mut vault, Encoding::Ansi, args)
}

/// `CredEnumerateW`。
///
/// # 契約
/// - 後: 文字列が UTF-16 の [`cred_enumerate_a`] @test(every_written_credential_is_listed) @test(sake::guests credstore::the_default_host_matches_windows)
///
/// # Errors
///
/// [`cred_enumerate_a`] と同じ。
pub fn cred_enumerate_w<V: Vault>(mut vault: V, args: (Va, Number, Va, WordOut)) -> Result<Answer, Halt> {
    enumerate(&mut vault, Encoding::Wide, args)
}

/// A 版か W 版の `CredReadDomainCredentials`。
fn domain(vault: &mut dyn Vault, chars: Encoding, (info, flags, count, out): (TargetInformationAt, Number, Va, WordOut)) -> Result<Answer, Halt> {
    clear(vault, (count, out))?;
    // TARGET_INFORMATION の先頭が TargetName。NULL の構造体は名前が無いのと同じ。
    let name = if info.at().get() == 0 { Ok(Some(info.at())) } else { pointer(vault, info.at()) };
    let Some(Some(name)) = touched(name)? else { return Ok(failed(WinError::INVALID_PARAMETER)) };
    let target = text(vault, chars, name);
    let Some(target) = touched(target)? else { return Ok(failed(WinError::INVALID_PARAMETER)) };
    let told = Told::to(vault, chars);
    let list = rendered(told, vault.store().domain(target.as_deref(), flags.0))?;
    answer(vault, list, (count, out))
}

/// `CredReadDomainCredentialsA(TARGET_INFORMATION, 旗, 数, 表)`。TargetName だけを引く。
///
/// # 契約
/// - 拒む: [`cred_enumerate_a`] と同じ
/// - 後: 受け取り先へ 0 を書いてから引き、答え方は [`cred_enumerate_a`] と同じ。触れない構造体と名前は ERROR_INVALID_PARAMETER
///   @test(every_written_credential_is_listed) @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests rawptr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn cred_read_domain_credentials_a<V: Vault>(mut vault: V, args: (TargetInformationAt, Number, Va, WordOut)) -> Result<Answer, Halt> {
    domain(&mut vault, Encoding::Ansi, args)
}

/// `CredReadDomainCredentialsW`。
///
/// # 契約
/// - 後: 文字列が UTF-16 の [`cred_read_domain_credentials_a`] @test(every_written_credential_is_listed) @test(sake::guests credstore::the_default_host_matches_windows)
///
/// # Errors
///
/// [`cred_read_domain_credentials_a`] と同じ。
pub fn cred_read_domain_credentials_w<V: Vault>(mut vault: V, args: (TargetInformationAt, Number, Va, WordOut)) -> Result<Answer, Halt> {
    domain(&mut vault, Encoding::Wide, args)
}
