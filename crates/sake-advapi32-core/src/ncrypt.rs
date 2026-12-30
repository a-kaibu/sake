//! ncrypt の鍵の保管の提供者の関数と、ncrypt の状態。開く答え・アルゴリズムの表・提供者の表は [`sake_cng_core::storage`]、鍵は
//! [`sake_cng_core::ncrypt`]。
//!
//! 引数の番地は ncrypt の関数ごとの順で、番地の幅は呼んだプログラムのもの。鍵を指していた呼び出しは最後のエラーを 0 にする。

use sake_cng_core::ncrypt::NcryptKeys;
use sake_cng_core::storage::{INVALID_HANDLE, INVALID_PARAMETER, StorageProviders};
use sake_core::cases;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use crate::cng_guest::{Borrowed, Cng};

pub mod agreement;
pub mod crypt;
pub mod keys;
pub mod listing;
pub mod named;
pub mod objects;
pub mod properties;
#[cfg(test)]
mod fixture;

cases! {
    /// ncrypt の、扱わない使い方。
    NcryptCase {
        UnreadableName = "読めないか長すぎる名前 (Windows で測っていない)",
        UnwritableOutput = "書けない出力先 (Windows で測っていない)",
        UnknownHandle = "渡していないか閉じた提供者のハンドル (Windows はハンドルの指す先を読む)",
        UnmeasuredOpen = "測っていない使い方の NCryptOpenKey",
        UnknownWalk = "渡していない状態の番地の NCryptEnumKeys (Windows は指す先を読む)",
        UnmeasuredCreate = "測っていない使い方の NCryptCreatePersistedKey か NCryptFinalizeKey",
        UnmeasuredImport = "測っていない使い方の NCryptImportKey",
        UnmeasuredExport = "測っていない使い方の NCryptExportKey",
        UnmeasuredSign = "測っていない使い方の NCryptSignHash",
        UnmeasuredCrypt = "測っていない使い方の NCryptEncrypt か NCryptDecrypt",
        UnmeasuredAgreement = "測っていない使い方の NCryptSecretAgreement",
        UnmeasuredDerive = "測っていない使い方の NCryptDeriveKey",
        UnmeasuredVerify = "測っていない使い方の NCryptVerifySignature",
        UnmeasuredProperty = "測っていない使い方の NCryptGetProperty か NCryptSetProperty",
        HandlesExhausted = "ハンドルを渡し尽くした NCryptOpenStorageProvider",
        HeapExhausted = "尽きたプロセスのヒープ",
        UnknownBuffer = "NCryptEnumAlgorithms の渡した並びでない番地の NCryptFreeBuffer (Windows で測っていない)",
    }
}

sake_winapi::word_args! {
    u32, std::convert::identity;
    /// 提供者・鍵・秘密のハンドル (NCRYPT_HANDLE)。
    ObjectHandle,
}
sake_winapi::portable_low!(ObjectHandle);

/// ncrypt の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Ncrypt {
    /// 開いた提供者。
    pub providers: StorageProviders,
    /// 渡した鍵。
    pub keys: NcryptKeys,
    /// 使った乱数の数。
    pub randoms: u64,
}

/// ncrypt の関数が借りる状態。
pub type View<'a> = Borrowed<'a, Ncrypt>;

/// 理由 `case` で止まる。
pub(crate) fn refused(case: NcryptCase) -> Halt {
    Halt::Refused(case.into())
}

/// ハンドルの出力先 `out` に `handle` を、呼んだ幅で書く。
pub(crate) fn give_handle(guest: &mut Guest<'_>, out: HandleOut, handle: u32) -> Result<(), Halt> {
    Cng::new(guest.reborrow(), NcryptCase::UnwritableOutput.into()).write(out.at(), &out.encoded(handle))
}

/// 提供者 `handle` が使えなければ、その答え。
///
/// # 契約
/// - 拒む: 開いていない NULL でないハンドルは `Refused`
/// - 後: NULL は INVALID_HANDLE、開いていれば `None` @test(sake::guests ncrypt::the_default_host_matches_windows)
pub(crate) fn refused_provider(state: &Ncrypt, handle: u32) -> Result<Option<Answer>, Halt> {
    if handle == 0 {
        return Ok(Some(Answer::new(INVALID_HANDLE)));
    }
    if !state.providers.holds(handle) {
        return Err(refused(NcryptCase::UnknownHandle));
    }
    Ok(None)
}

/// 提供者と鍵の出力先のどちらかが使えなければ、その答え。
///
/// # 契約
/// - 拒む: [`refused_provider`] の拒むもの
/// - 後: 提供者の答えが先で、次に NULL の出力先は INVALID_PARAMETER、他は `None` @test(sake::guests ncryptkey::the_default_host_matches_windows)
pub(crate) fn refused_key_call(state: &Ncrypt, (provider, out): (u32, Va)) -> Result<Option<Answer>, Halt> {
    Ok(match refused_provider(state, provider)? {
        Some(answer) => Some(answer),
        None if out.get() == 0 => Some(Answer::new(INVALID_PARAMETER)),
        None => None,
    })
}

/// 提供者と鍵の出力先と鍵の名前を読む呼び出し。引数で答えが決まらなければ、読んだ名前で `then` を呼ぶ。
pub(crate) fn on_named(
    view: &mut View<'_>,
    (provider, out, name): (u32, HandleOut, Va),
    then: impl FnOnce(Cng<'_>, &mut Ncrypt, Option<Vec<u16>>) -> Result<Answer, Halt>,
) -> Result<Answer, Halt> {
    let (mut cng, state) = view.parts(NcryptCase::UnreadableName);
    if let Some(answer) = refused_key_call(state, (provider, out.at()))? {
        return Ok(answer);
    }
    let name = cng.key_name_at(name)?;
    then(cng, state, name)
}

/// 鍵を指していた答え (`on_key`) なら、最後のエラーを 0 にする `status`。
pub(crate) const fn on_key_status(status: u32, on_key: bool) -> Answer {
    if on_key { Answer::fail(sake_winapi::error::WinError::SUCCESS, status) } else { Answer::new(status) }
}

/// 鍵の答え `answer` を書いて状態を返す。鍵を指していたら最後のエラーは 0。
pub(crate) fn answered(cng: &mut Cng<'_>, answer: sake_cng_core::ncrypt::Answer, out: (Va, Va)) -> Result<Answer, Halt> {
    let given = cng.give(answer.output, out)?;
    Ok(on_key_status(given.value, answer.on_key))
}
