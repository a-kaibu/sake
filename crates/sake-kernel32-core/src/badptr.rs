//! 番地に触れられるかを試す関数 (IsBadReadPtr・IsBadCodePtr・IsBadStringPtrA・IsBadStringPtrW・IsBadWritePtr)。
//!
//! Windows 実機 (guest/badptr.golden) は範囲へ順に触れて確かめ、最後のエラーを変えない。見張りのページは触れたので外れ、
//! 触れられなかったと答える。IsBadWritePtr は書けるかを同じように答え、中身を変えない (guest/shdir.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::memory::regions::Region;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use sake_mem::guest::host_len;

/// 触る操作が触れられないメモリで失敗したか。
fn faults<T>(access: Result<T, Halt>) -> Result<bool, Halt> {
    match access {
        Ok(_) => Ok(false),
        Err(Halt::Fault(_)) => Ok(true),
        Err(other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => Err(other),
    }
}

/// 試す範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    /// 何にも触れない (どの番地でも触れられると答える)。
    Nothing,
    /// 番地の空間の終わりを超える (触れずに触れられないと答える)。
    Wraps,
    /// 続くバイトの数。
    Bytes(u32),
}

/// 番地 `at` からの `bytes` バイトの試す範囲。
///
/// # 契約
/// - 後: 0 バイトなら `Nothing`、最後のバイトの番地が 32 ビットを超えれば `Wraps`、他は `Bytes` @kani(bad_pointer_spans) @test(sake::guests badptr::the_default_host_matches_windows)
const fn asked(at: u32, bytes: u32) -> Asked {
    let Some(rest) = bytes.checked_sub(1) else { return Asked::Nothing };
    match (Region { base: at, len: rest }).end() {
        Some(_) => Asked::Bytes(bytes),
        None => Asked::Wraps,
    }
}

/// `IsBadWritePtr(番地, 大きさ)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 大きさ 0 か全て書ければ FALSE、他は TRUE。中身と最後のエラーは変えない @test(sake::guests shdir::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 確かめるためにゲストのメモリを借りた後で止まる
///
/// # Errors
/// 読めない以外の失敗。
pub fn is_bad_write_ptr(mut guest: Guest<'_>, (address, size): (Va, DataLength)) -> Result<Answer, Halt> {
    let bad = match asked(address.get(), size.0) {
        Asked::Nothing => false,
        Asked::Wraps => true,
        Asked::Bytes(bytes) => faults(guest.writable(address, host_len(bytes)))?,
    };
    Ok(Answer::new(u32::from(bad)))
}

/// 番地 `at` からの `bytes` バイトを読めなければ TRUE。
///
/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: [`asked`] の範囲の全てを読めれば FALSE、読めなければ TRUE。最後のエラーは変えない @test(sake::guests badptr::the_default_host_matches_windows)
fn unreadable(mut guest: Guest<'_>, at: Va, bytes: u32) -> Result<Answer, Halt> {
    let bad = match asked(at.get(), bytes) {
        Asked::Nothing => false,
        Asked::Wraps => true,
        Asked::Bytes(bytes) => faults(guest.readable(at, host_len(bytes)))?,
    };
    Ok(Answer::new(u32::from(bad)))
}

/// # 契約
/// - 拒む: [`unreadable`] の拒むもの
/// - 後: [`unreadable`] の答え @test(sake::guests badptr::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`unreadable`] の失敗
///
/// # Errors
/// 読めない以外の失敗。
pub fn is_bad_read_ptr(guest: Guest<'_>, (at, bytes): (Va, DataLength)) -> Result<Answer, Halt> {
    unreadable(guest, at, bytes.0)
}

/// # 契約
/// - 拒む: [`unreadable`] の拒むもの
/// - 後: 1 バイトの [`unreadable`] の答え (実行できるかは見ない) @test(sake::guests badptr::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`unreadable`] の失敗
///
/// # Errors
/// 読めない以外の失敗。
pub fn is_bad_code_ptr(guest: Guest<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    unreadable(guest, at, 1)
}

/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 終わりの 0 か `most` バイトまでを読めれば FALSE (0 バイトならどの番地でも)、読めなければ TRUE。最後のエラーは変えない @test(sake::guests badptr::the_default_host_matches_windows)
///
/// # Errors
/// 読めない以外の失敗。
pub fn is_bad_string_ptr_a(mut guest: Guest<'_>, (at, most): (Va, DataLength)) -> Result<Answer, Halt> {
    let bad = most.0 != 0 && faults(guest.c_string(at, host_len(most.0)))?;
    Ok(Answer::new(u32::from(bad)))
}

/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 終わりの 0 か `most` 文字までを読めれば FALSE (0 文字ならどの番地でも)、読めなければ TRUE。最後のエラーは変えない @test(sake::guests badptr::the_default_host_matches_windows)
///
/// # Errors
/// 読めない以外の失敗。
pub fn is_bad_string_ptr_w(mut guest: Guest<'_>, (at, most): (Va, DataLength)) -> Result<Answer, Halt> {
    let bad = most.0 != 0 && faults(guest.wide_string(at, host_len(most.0)))?;
    Ok(Answer::new(u32::from(bad)))
}
