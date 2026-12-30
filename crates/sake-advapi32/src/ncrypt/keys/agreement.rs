//! `NCryptSecretAgreement` と `NCryptDeriveKey`。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{Capacity, Flags};
use sake::win::ctx::Ctx;
use sake_cng_core::ncrypt::agreement::{Agreeing, Deriving, Parameter};
use sake_cng_core::Output;

use super::{on_key_status, refusal};
use crate::cng_guest::{Refusal, bytes_at, give, name_at, room, word_at};
use crate::ncrypt::cases::NcryptCase;
use crate::ncrypt::{Ncrypt, ObjectHandle, put};

/// `NCryptSecretAgreement(秘密の鍵, 相手の鍵, 値の出力先, 旗)`。
///
/// # 契約
/// - 拒む: 二つとも鍵なのに NULL の出力先、[`sake_cng_core::ncrypt::NcryptKeys::agree`] の拒むもの、書けない出力先は `Unsupported`
/// - 後: agree の答え。成功は値のハンドルを書き、鍵を二つ指していれば最後のエラーは 0 @test(sake::guests ncryptecdh::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で書けずに止まる
pub(in crate::ncrypt) fn secret_agreement(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(private), ObjectHandle(public), out, Flags(flags)): (ObjectHandle, ObjectHandle, Va, Flags),
) -> Result<Reply, End> {
    const API: &str = "NCryptSecretAgreement";
    let unmeasured = refusal(API, NcryptCase::UnmeasuredAgreement);
    if ctx.dll().keys.holds(private) && ctx.dll().keys.holds(public) && out.get() == 0 {
        return Err(unmeasured.end());
    }
    let agreed = ctx.dll_mut().keys.agree(Agreeing { private, public, flags }).ok_or(unmeasured.end())?;
    if let Some(secret) = agreed.secret {
        put(ctx, API, out, secret)?;
    }
    on_key_status(ctx, agreed.status, agreed.on_keys)
}

/// NCryptBufferDesc `at` の中身。NULL なら空。
///
/// # 契約
/// - 拒む: 読めないもの、64 を超える数は `Unsupported`
/// - 後: 並びの順の種類と中身 @test(sake::guests ncryptecdh::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
fn parameters_at(ctx: &mut Ctx<'_, '_, Ncrypt>, unmeasured: Refusal, at: Va) -> Result<Vec<Parameter>, End> {
    let mut parameters = Vec::new();
    if at.get() == 0 {
        return Ok(parameters);
    }
    let count = word_at(ctx, unmeasured, Va::new(at.get().wrapping_add(4)))?;
    if count > PARAMETER_LIMIT {
        return Err(unmeasured.end());
    }
    let mut buffer = word_at(ctx, unmeasured, Va::new(at.get().wrapping_add(8)))?;
    for _ in 0..count {
        let length = Capacity(word_at(ctx, unmeasured, Va::new(buffer))?);
        let kind = word_at(ctx, unmeasured, Va::new(buffer.wrapping_add(4)))?;
        let value = Va::new(word_at(ctx, unmeasured, Va::new(buffer.wrapping_add(8)))?);
        parameters.push(Parameter { kind, value: bytes_at(ctx, unmeasured, value, length)? });
        buffer = buffer.wrapping_add(BUFFER_SIZE);
    }
    Ok(parameters)
}

/// `NCryptDeriveKey(値, 方式, 引数, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 読めないもの、[`sake_cng_core::ncrypt::NcryptKeys::derive`] の拒むもの、書けない出力先は `Unsupported`
/// - 後: derive の答えを書く。最後のエラーは変えない @test(sake::guests ncryptecdh::the_default_host_matches_windows)
pub(in crate::ncrypt) fn derive_key(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(secret), kdf, list, out, length, result, Flags(flags)): (ObjectHandle, Va, Va, Va, Capacity, Va, Flags),
) -> Result<Reply, End> {
    let unmeasured = refusal("NCryptDeriveKey", NcryptCase::UnmeasuredDerive);
    let kdf = name_at(ctx, unmeasured, kdf)?;
    let parameters = parameters_at(ctx, unmeasured, list)?;
    let request = Deriving { kdf: kdf.as_deref(), parameters: &parameters, flags, room: room(out, length) };
    let derived = ctx.dll().keys.derive(secret, result.get() != 0, request).ok_or(unmeasured.end())?;
    give(ctx, unmeasured, Output { status: derived.status, length: derived.length, bytes: derived.bytes }, (out, result))
}

/// 読む NCryptBuffer の数の上限。
const PARAMETER_LIMIT: u32 = 64;
/// NCryptBuffer の大きさ (32 ビット)。
const BUFFER_SIZE: u32 = 12;
