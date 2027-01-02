//! 資格情報の関数 (advapi32 の `CredWrite`・`CredRead`・`CredDelete`・`CredEnumerate`・`CredReadDomainCredentials` と、資格情報を名前に直す
//! `CredMarshalCredential`・`CredUnmarshalCredential`・`CredIsMarshaledCredential`)。
//!
//! 置き場の規則は [`crate::store`]、名前の規則は [`crate::marshal`]。ここはゲストの構造体と文字列を読み、答えを書く。A 版は文字列を
//! 既定のコードページで UTF-16 に直して置き、返すときに戻す。blob と属性の値はそのままのバイト。

pub mod listing;
pub mod marshaling;
mod reading;
pub mod storing;
#[cfg(test)]
mod tests;

use sake_winapi::word::Word;
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::codepage::{self, CodePage};
use sake_winapi::alloc::Blocks;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Advapi32Case;
use crate::store::{Refusal, Store};

/// 読む文字列の長さの上限。どの欄の上限よりも長い。
const LONGEST: usize = 32_768;

/// 資格情報の関数の触る所。
pub trait Vault {
    /// メモリとヒープ。
    fn blocks(&mut self) -> &mut dyn Blocks;

    /// 資格情報の置き場。
    fn store(&mut self) -> &mut Store;

    /// 機械の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// プログラムの番地の幅。
    fn word(&self) -> Word;

    /// 今の時刻 (FILETIME)。
    fn now(&mut self) -> u64;
}

/// 理由 `case` で止まる。
fn refused(case: Advapi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 最後のエラーを `error` にして FALSE。
const fn failed(error: WinError) -> Answer {
    Answer::fail(error, 0)
}

/// 最後のエラーを 0 にして TRUE。
const DONE: Answer = Answer::fail(WinError::SUCCESS, 1);

/// 置き場が断った答え。
const fn declined(refusal: Refusal) -> Answer {
    failed(match refusal {
        Refusal::Parameter => WinError::INVALID_PARAMETER,
        Refusal::Flags => WinError::code::<1004>(),
        Refusal::NotFound => WinError::code::<1168>(),
        Refusal::UserName => WinError::code::<2202>(),
        Refusal::TooLarge => WinError::code::<1783>(),
        Refusal::Bound => WinError::code::<1734>(),
        Refusal::NoCertificate => WinError::code::<0x8010_002C>(),
    })
}

/// 呼んだプログラムのメモリ。
fn guest(vault: &mut dyn Vault) -> Guest<'_> {
    let blocks = vault.blocks();
    let process = blocks.process();
    Guest::new(blocks, process)
}

/// 番地 `at` の、0 で終わる文字列の UTF-16 の単位。NULL は `None`。
///
/// [`LONGEST`] を超える文字列と、変換できない A 版の文字列は扱わない。
fn text(vault: &mut dyn Vault, chars: Encoding, at: Va) -> Result<Option<Vec<u16>>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let long = || refused(Advapi32Case::CredentialTextOver32k);
    Ok(Some(match chars {
        Encoding::Wide => guest(vault).wide_string(at, LONGEST)?.ok_or_else(long)?,
        Encoding::Ansi => {
            let bytes = guest(vault).c_string(at, LONGEST)?.ok_or_else(long)?;
            codepage::wide(&bytes, vault.code_page()).ok_or_else(|| refused(Advapi32Case::UnreadableName))?
        }
    }))
}

/// 番地 `at` の、呼んだ側の番地の幅の番地。4 GiB より先は `None`。
fn pointer(vault: &mut dyn Vault, at: Va) -> Result<Option<Va>, Halt> {
    if vault.word().is_wide() {
        let wide = u64::from_le_bytes(guest(vault).read(at)?);
        return Ok(u32::try_from(wide).ok().map(Va::new));
    }
    let [narrow] = guest(vault).words(at)?;
    Ok(Some(Va::new(narrow)))
}

/// 引数のメモリに触れられなければ `None`。実機は引数の例外を自分で受けて ERROR_INVALID_PARAMETER にする
/// (guest/rawptr.golden の CredWrite*・CredRead*・CredDelete*)。
fn touched<T>(read: Result<T, Halt>) -> Result<Option<T>, Halt> {
    Ok(read.or_fault()?.ok())
}

/// `size` バイトの新しいブロック。
fn block(vault: &mut dyn Vault, size: usize) -> Result<u32, Halt> {
    let exhausted = || refused(Advapi32Case::HeapExhausted);
    let size = sake_num::len32(size).ok_or_else(exhausted)?;
    vault.blocks().take(size, false)?.ok_or_else(exhausted)
}
