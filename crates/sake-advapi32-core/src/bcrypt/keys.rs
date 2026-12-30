//! 公開鍵の API: `BCryptImportKeyPair`・`BCryptGenerateKeyPair`・`BCryptFinalizeKeyPair`・`BCryptSignHash`・
//! `BCryptVerifySignature`・`BCryptExportKey`・`BCryptDestroyKey`。
//! ゲストから値を読み、[`sake_cng_core`] に答えを出させて書き戻す。

use sake_cng_core::{Held, INVALID_HANDLE, INVALID_PARAMETER, Key, Request, Unfinished, blob_type};
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, PaddingAt};
use sake_winapi::step::{Answer, Halt};

use super::SUCCESS;
use super::calls::{AlgorithmHandle, Bcrypt, BcryptCase, View, refused};
use crate::cng_guest::{room, seed};
use crate::random::Stream;

#[cfg(test)]
mod tests;

sake_winapi::word_args! {
    u32, std::convert::identity;
    /// 鍵のハンドル (BCRYPT_KEY_HANDLE)。
    KeyHandle,
}
sake_winapi::portable_low!(KeyHandle);

/// BCRYPT_NO_KEY_VALIDATION。
const NO_KEY_VALIDATION: u32 = 8;
/// 読み込みが拒む旗。
const BAD_IMPORT_FLAG: u32 = 1;

/// 提供者 `handle` のアルゴリズム。NULL は `None`、公開鍵の提供者でなければ `Refused`。
fn provider_algorithm(state: &Bcrypt, case: BcryptCase, handle: u32) -> Result<Option<sake_cng_core::Algorithm>, Halt> {
    if handle == 0 {
        return Ok(None);
    }
    state.keys.algorithm(handle).map(Some).ok_or_else(|| refused(case))
}

/// `BCryptImportKeyPair(提供者, 包む鍵, 並びの種類, 鍵の出力先, 並び, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 公開鍵の提供者でないハンドル、包む鍵、測っていない旗と並び、書けない出力先は `Refused`
/// - 後: 提供者が NULL なら STATUS_INVALID_HANDLE、種類が NULL か旗が 1 なら STATUS_INVALID_PARAMETER。他は [`Key::import`] の答えで、成功ならだけ鍵を書く @test(sake::guests bcryptkey::the_default_host_matches_windows)
/// - 失敗: 鍵を置いた後で書けずに止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn import_key_pair(mut view: View<'_>, (AlgorithmHandle(handle), wrap, kind, out, input, length, Flags(flags)): (AlgorithmHandle, KeyHandle, Va, HandleOut, Va, Capacity, Flags)) -> Result<Answer, Halt> {
    const CASE: BcryptCase = BcryptCase::UnmeasuredImport;
    let (mut cng, state) = view.parts(CASE);
    let Some(algorithm) = provider_algorithm(state, CASE, handle)? else { return Ok(Answer::new(INVALID_HANDLE)) };
    if wrap.0 != 0 || out.at().get() == 0 {
        return Err(refused(CASE));
    }
    cng.case = BcryptCase::UnreadableName.into();
    let Some(kind) = cng.name_at(kind)? else { return Ok(Answer::new(INVALID_PARAMETER)) };
    cng.case = CASE.into();
    match flags {
        0 | NO_KEY_VALIDATION => {}
        BAD_IMPORT_FLAG => return Ok(Answer::new(INVALID_PARAMETER)),
        _ => return Err(refused(CASE)),
    }
    if input.get() == 0 && length.0 != 0 {
        return Err(refused(CASE));
    }
    let blob = cng.bytes_at(input, length)?;
    let answer = Key::import(algorithm, blob_type(&kind), &blob).ok_or_else(|| refused(CASE))?;
    let key = match answer {
        Ok(key) => key,
        Err(status) => return Ok(Answer::new(status)),
    };
    let key = state.keys.add(Held::Ready(key)).ok_or_else(|| refused(BcryptCase::KeysExhausted))?;
    cng.write(out.at(), &out.encoded(key))?;
    Ok(Answer::new(SUCCESS))
}

/// ハンドル `handle` の鍵。渡していなければ `Refused`。
fn held(state: &Bcrypt, handle: u32) -> Result<Held, Halt> {
    state.keys.key(handle).ok_or_else(|| refused(BcryptCase::UnknownKey))
}

/// 署名の確認と書き出しに使える鍵。仕上げていなければ、その関数の答え。
fn usable(state: &Bcrypt, case: BcryptCase, handle: u32) -> Result<Result<Key, Answer>, Halt> {
    Ok(match held(state, handle)? {
        Held::Ready(key) => Ok(key),
        Held::Unfinished(started) => Err(Answer::new(started.use_refusal().ok_or_else(|| refused(case))?)),
    })
}

/// `BCryptGenerateKeyPair(提供者, 鍵の出力先, ビット数, 旗)`。
///
/// # 契約
/// - 拒む: 公開鍵の提供者でないハンドル、NULL の出力先、[`Unfinished::begin`] が拒むもの、書けない出力先は `Refused`
/// - 後: 提供者が NULL なら STATUS_INVALID_HANDLE。他は [`Unfinished::begin`] の答えで、成功ならだけ鍵を書く @test(sake::guests bcryptsign::the_default_host_matches_windows)
/// - 失敗: 鍵を置いた後で書けずに止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn generate_key_pair(mut view: View<'_>, (AlgorithmHandle(handle), out, bits, Flags(flags)): (AlgorithmHandle, HandleOut, Capacity, Flags)) -> Result<Answer, Halt> {
    const CASE: BcryptCase = BcryptCase::UnmeasuredGenerate;
    let (mut cng, state) = view.parts(CASE);
    let Some(algorithm) = provider_algorithm(state, CASE, handle)? else { return Ok(Answer::new(INVALID_HANDLE)) };
    if out.at().get() == 0 {
        return Err(refused(CASE));
    }
    let started = match Unfinished::begin(algorithm, Request { bits: bits.0, flags }).ok_or_else(|| refused(CASE))? {
        Ok(started) => started,
        Err(status) => return Ok(Answer::new(status)),
    };
    let key = state.keys.add(Held::Unfinished(started)).ok_or_else(|| refused(BcryptCase::KeysExhausted))?;
    cng.write(out.at(), &out.encoded(key))?;
    Ok(Answer::new(SUCCESS))
}

/// `BCryptFinalizeKeyPair(鍵, 旗)`。
///
/// # 契約
/// - 拒む: 渡していない鍵と、作れない大きさは `Refused`
/// - 後: 旗が 0 でなければ STATUS_INVALID_PARAMETER、仕上げ済みなら STATUS_INVALID_HANDLE、他は鍵を作って STATUS_SUCCESS @test(sake::guests bcryptsign::the_default_host_matches_windows)
/// - 失敗: 乱数の番号を進めた後で作れずに止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn finalize_key_pair(view: View<'_>, (KeyHandle(handle), Flags(flags)): (KeyHandle, Flags)) -> Result<Answer, Halt> {
    let state = view.state;
    let key = held(state, handle)?;
    if flags != 0 {
        return Ok(Answer::new(INVALID_PARAMETER));
    }
    let Held::Unfinished(started) = key else { return Ok(Answer::new(INVALID_HANDLE)) };
    let seed = seed(Stream::Cng, &mut state.randoms);
    let made = started.finish(seed).ok_or_else(|| refused(BcryptCase::UnmeasuredGenerate))?;
    state.keys.put(handle, Held::Ready(made));
    Ok(Answer::new(SUCCESS))
}

/// `BCryptSignHash(鍵, padding info, ハッシュ, 大きさ, 署名の出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 渡していない鍵、NULL の大きさの出力先、[`Key::sign`] が拒む使い方、書けない出力先は `Refused`
/// - 後: 仕上げていない鍵は [`Unfinished::sign_refusal`]、他は [`Key::sign`] の答えを書く @test(sake::guests bcryptsign::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn sign_hash(
    mut view: View<'_>,
    (KeyHandle(handle), padding, hash, hash_length, out, length, result, Flags(flags)): (KeyHandle, PaddingAt, Va, Capacity, Va, Capacity, Va, Flags),
) -> Result<Answer, Halt> {
    const CASE: BcryptCase = BcryptCase::UnmeasuredSign;
    let (mut cng, state) = view.parts(CASE);
    let key = match held(state, handle)? {
        Held::Ready(key) => key,
        Held::Unfinished(started) => return Ok(Answer::new(started.sign_refusal())),
    };
    if result.get() == 0 {
        return Err(refused(CASE));
    }
    let flags = key.public().pad_flags(flags);
    let (padding, hash) = cng.signed_input(flags.info_form(), (padding, hash, hash_length))?;
    let seed = seed(Stream::Cng, &mut state.randoms);
    let output = key.sign(padding, flags, &hash, room(out, length), seed).ok_or_else(|| refused(CASE))?;
    cng.give(output, (out, result))
}

/// `BCryptVerifySignature(鍵, padding info, ハッシュ, 大きさ, 署名, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 渡していない鍵と、[`sake_cng_core::PublicKey::verify`] が拒む使い方は `Refused`
/// - 後: 仕上げていない鍵は STATUS_INVALID_HANDLE、他は [`sake_cng_core::PublicKey::verify`] の答え @test(sake::guests bcryptkey::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn verify_signature(mut view: View<'_>, (KeyHandle(handle), padding, hash, hash_length, signature, signature_length, Flags(flags)): (KeyHandle, PaddingAt, Va, Capacity, Va, Capacity, Flags)) -> Result<Answer, Halt> {
    const CASE: BcryptCase = BcryptCase::UnmeasuredVerify;
    let (mut cng, state) = view.parts(CASE);
    let key = match usable(state, CASE, handle)? {
        Ok(key) => key,
        Err(answer) => return Ok(answer),
    };
    let flags = key.public().pad_flags(flags);
    let (padding, hash) = cng.signed_input(flags.info_form(), (padding, hash, hash_length))?;
    let signature = cng.bytes_at(signature, signature_length)?;
    let status = key.public().verify(padding, flags, &hash, &signature).ok_or_else(|| refused(CASE))?;
    Ok(Answer::new(status))
}

/// `BCryptExportKey(鍵, 包む鍵, 並びの種類, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 渡していない鍵、包む鍵、NULL の種類か大きさの出力先、0 でない旗、[`Key::export`] が拒む種類、書けない出力先は `Refused`
/// - 後: 仕上げていない鍵は STATUS_INVALID_HANDLE、他は [`Key::export`] の答えを書く @test(sake::guests bcryptkey::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn export_key(mut view: View<'_>, (KeyHandle(handle), wrap, kind, out, length, result, Flags(flags)): (KeyHandle, KeyHandle, Va, Va, Capacity, Va, Flags)) -> Result<Answer, Halt> {
    const CASE: BcryptCase = BcryptCase::UnmeasuredExport;
    if wrap.0 != 0 || result.get() == 0 || flags != 0 {
        return Err(refused(CASE));
    }
    let (mut cng, state) = view.parts(BcryptCase::UnreadableName);
    let Some(kind) = cng.name_at(kind)? else { return Err(refused(CASE)) };
    cng.case = CASE.into();
    let key = match usable(state, CASE, handle)? {
        Ok(key) => key,
        Err(answer) => return Ok(answer),
    };
    let output = key.export(blob_type(&kind), room(out, length)).ok_or_else(|| refused(CASE))?;
    cng.give(output, (out, result))
}

/// `BCryptDestroyKey(鍵)`。
///
/// # 契約
/// - 拒む: 渡していないか壊した鍵は `Refused`
/// - 後: NULL なら STATUS_INVALID_HANDLE、他は鍵を捨てて STATUS_SUCCESS @test(sake::guests bcryptkey::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn destroy_key(view: View<'_>, (KeyHandle(handle),): (KeyHandle,)) -> Result<Answer, Halt> {
    if handle == 0 {
        return Ok(Answer::new(INVALID_HANDLE));
    }
    if !view.state.keys.destroy(handle) {
        return Err(refused(BcryptCase::UnknownKey));
    }
    Ok(Answer::new(SUCCESS))
}
