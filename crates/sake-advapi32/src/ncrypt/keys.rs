//! ncrypt の鍵の関数。ゲストから値を読み、[`sake_cng_core::ncrypt`] に答えを出させて書き戻す。

use sake_advapi32_core::random::Stream;
use sake::end::End;
use sake::guest::Va;
use sake::win::portable::{BufferListAt, HandleOut, PaddingAt};
use sake::win::Reply;
use sake::win::args::{Capacity, Flags};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_cng_core::ncrypt::{Answer, Creation, Export, Flagged, Import, Opening, Signing, Verification};
use sake_cng_core::storage::{INVALID_HANDLE, SUCCESS};

mod agreement;
mod encryption;

pub(super) use agreement::{derive_key, secret_agreement};
pub(super) use encryption::{decrypt, encrypt};

use super::cases::NcryptCase;
use super::{Ncrypt, ObjectHandle, give_handle, refused_key_call, refused_provider};
use crate::cng_guest::{Refusal, bytes_at, give, key_name_at, name_at, room, seed, signed_input};

/// API `api` の、扱わない使い方 `case`。
fn refusal(api: &'static str, case: NcryptCase) -> Refusal {
    Refusal { api, case: case.into() }
}

/// 鍵の答え `answer` を書いて状態を返す。鍵を指していたら最後のエラーは 0。
fn answered(ctx: &mut Ctx<'_, '_, Ncrypt>, refusal: Refusal, answer: Answer, out: (Va, Va)) -> Result<Reply, End> {
    if answer.on_key {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    give(ctx, refusal, answer.output, out)
}

/// `NCryptCreatePersistedKey(提供者, 鍵の出力先, アルゴリズム, 鍵の名前, 旧い鍵の種類, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、[`sake_cng_core::ncrypt::NcryptKeys::create`] の拒むもの、書けない出力先は `Unsupported`
/// - 後: NULL の提供者は INVALID_HANDLE、NULL の出力先は INVALID_PARAMETER、他は create の答えで、成功ならだけ鍵を書く。NULL のアルゴリズムは最後のエラーを 0 にする @test(sake::guests ncryptkey::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 鍵を置いた後で書けずに止まる
pub(super) fn create_persisted_key(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(provider), out, algorithm, name, Flags(spec), Flags(flags)): (ObjectHandle, HandleOut, Va, Va, Flags, Flags),
) -> Result<Reply, End> {
    const API: &str = "NCryptCreatePersistedKey";
    if let Some(refused) = refused_key_call(ctx, API, (provider, out))? {
        return Ok(refused);
    }
    let name = key_name_at(ctx, refusal(API, NcryptCase::UnreadableName), name)?;
    let algorithm = name_at(ctx, refusal(API, NcryptCase::UnreadableName), algorithm)?;
    if algorithm.is_none() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    match ctx.dll_mut().keys.create(Creation { algorithm: algorithm.as_deref(), name: name.as_deref(), spec, flags }).ok_or(refusal(API, NcryptCase::UnmeasuredCreate).end())? {
        Ok(key) => {
            ctx.dll_mut().keys.opened_by(Opening { key, provider });
            give_handle(ctx, API, out, key)?;
            Ok(Reply::Return(SUCCESS))
        }
        Err(status) => Ok(Reply::Return(status)),
    }
}

/// `NCryptFinalizeKey(鍵, 旗)`。
///
/// # 契約
/// - 拒む: 作れない鍵は `Unsupported`
/// - 後: [`sake_cng_core::ncrypt::NcryptKeys::finalize`] の答え。鍵のハンドルなら最後のエラーは 0 @test(sake::guests ncryptkey::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 乱数の番号を進めた後で作れずに止まる
pub(super) fn finalize_key(ctx: &mut Ctx<'_, '_, Ncrypt>, (ObjectHandle(handle), Flags(flags)): (ObjectHandle, Flags)) -> Result<Reply, End> {
    const API: &str = "NCryptFinalizeKey";
    let refusal = refusal(API, NcryptCase::UnmeasuredCreate);
    let seed = if ctx.dll().keys.pending(handle) { seed(Stream::KeyStorage, &mut ctx.dll_mut().randoms) } else { [0; 32] };
    let answer = ctx.dll_mut().keys.finalize(Flagged { handle, flags }, seed).ok_or(refusal.end())?;
    answered(ctx, refusal, answer, (Va::new(0), Va::new(0)))
}

/// `NCryptImportKey(提供者, 包む鍵, 並びの種類, 追加の引数, 鍵の出力先, 並び, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、包む鍵と追加の引数、NULL の出力先、[`sake_cng_core::ncrypt::NcryptKeys::import`] の拒むもの、書けない出力先は `Unsupported`
/// - 後: NULL の提供者は INVALID_HANDLE、他は import の答えで、成功ならだけ鍵を書く @test(sake::guests ncryptkey::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 鍵を置いた後で書けずに止まる
pub(super) fn import_key(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(provider), wrap, kind, parameters, out, input, length, Flags(flags)): (ObjectHandle, ObjectHandle, Va, BufferListAt, HandleOut, Va, Capacity, Flags),
) -> Result<Reply, End> {
    const API: &str = "NCryptImportKey";
    let unmeasured = refusal(API, NcryptCase::UnmeasuredImport);
    if let Some(refused) = refused_provider(ctx, API, provider)? {
        return Ok(refused);
    }
    if wrap.0 != 0 || parameters.at().get() != 0 || out.at().get() == 0 {
        return Err(unmeasured.end());
    }
    let kind = name_at(ctx, refusal(API, NcryptCase::UnreadableName), kind)?;
    let blob = if input.get() == 0 { None } else { Some(bytes_at(ctx, unmeasured, input, length)?) };
    let request = Import { kind: kind.as_deref(), blob: blob.as_deref(), flags };
    let imported = ctx.dll_mut().keys.import(request).ok_or(unmeasured.end())?;
    if imported.cleared {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    match imported.result {
        Ok(key) => {
            ctx.dll_mut().keys.opened_by(Opening { key, provider });
            give_handle(ctx, API, out, key)?;
            Ok(Reply::Return(SUCCESS))
        }
        Err(status) => Ok(Reply::Return(status)),
    }
}

/// `NCryptExportKey(鍵, 包む鍵, 並びの種類, 追加の引数, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 包む鍵と追加の引数、NULL の大きさの出力先、[`sake_cng_core::ncrypt::NcryptKeys::export`] の拒むもの、書けない出力先は `Unsupported`
/// - 後: export の答えを書く @test(sake::guests ncryptkey::the_default_host_matches_windows)
pub(super) fn export_key(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(handle), wrap, kind, parameters, out, length, result, Flags(flags)): (ObjectHandle, ObjectHandle, Va, BufferListAt, Va, Capacity, Va, Flags),
) -> Result<Reply, End> {
    const API: &str = "NCryptExportKey";
    let unmeasured = refusal(API, NcryptCase::UnmeasuredExport);
    if wrap.0 != 0 || parameters.at().get() != 0 || result.get() == 0 {
        return Err(unmeasured.end());
    }
    let kind = name_at(ctx, refusal(API, NcryptCase::UnreadableName), kind)?;
    let request = Export { kind: kind.as_deref(), room: room(out, length), flags };
    let output = ctx.dll().keys.export(handle, request).ok_or(unmeasured.end())?;
    give(ctx, unmeasured, output, (out, result))
}

/// `NCryptSignHash(鍵, padding info, ハッシュ, 大きさ, 署名の出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: NULL の大きさの出力先、[`sake_cng_core::ncrypt::NcryptKeys::sign`] の拒むもの、書けない出力先は `Unsupported`
/// - 後: sign の答えを書く。鍵のハンドルなら最後のエラーは 0 @test(sake::guests ncryptkey::the_default_host_matches_windows)
pub(super) fn sign_hash(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(handle), padding, hash, hash_length, out, length, result, Flags(flags)): (ObjectHandle, PaddingAt, Va, Capacity, Va, Capacity, Va, Flags),
) -> Result<Reply, End> {
    const API: &str = "NCryptSignHash";
    let unmeasured = refusal(API, NcryptCase::UnmeasuredSign);
    if !ctx.dll().keys.holds(handle) {
        return Ok(Reply::Return(INVALID_HANDLE));
    }
    if result.get() == 0 {
        return Err(unmeasured.end());
    }
    let form = ctx.dll().keys.info_form(Flagged { handle, flags });
    let (padding, hash) = signed_input(ctx, unmeasured, form, (padding, hash, hash_length))?;
    let seed = if ctx.dll().keys.signs(handle) { seed(Stream::KeyStorage, &mut ctx.dll_mut().randoms) } else { [0; 32] };
    let request = Signing { padding, flags, hash: &hash, room: room(out, length) };
    let answer = ctx.dll().keys.sign(handle, request, seed).ok_or(unmeasured.end())?;
    answered(ctx, unmeasured, answer, (out, result))
}

/// `NCryptVerifySignature(鍵, padding info, ハッシュ, 大きさ, 署名, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: [`sake_cng_core::ncrypt::NcryptKeys::verify`] の拒むものは `Unsupported`
/// - 後: verify の答え @test(sake::guests ncryptkey::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
pub(super) fn verify_signature(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(handle), padding, hash, hash_length, signature, signature_length, Flags(flags)): (ObjectHandle, PaddingAt, Va, Capacity, Va, Capacity, Flags),
) -> Result<Reply, End> {
    const API: &str = "NCryptVerifySignature";
    let unmeasured = refusal(API, NcryptCase::UnmeasuredVerify);
    if !ctx.dll().keys.holds(handle) {
        return Ok(Reply::Return(INVALID_HANDLE));
    }
    let form = ctx.dll().keys.info_form(Flagged { handle, flags });
    let (padding, hash) = signed_input(ctx, unmeasured, form, (padding, hash, hash_length))?;
    let signature = bytes_at(ctx, unmeasured, signature, signature_length)?;
    let request = Verification { padding, flags, hash: &hash, signature: &signature };
    let status = ctx.dll().keys.verify(handle, request).ok_or(unmeasured.end())?;
    Ok(Reply::Return(status))
}

/// 何も書かない答え。`on_key` (鍵のハンドル) なら最後のエラーを 0 にする。
fn on_key_status(ctx: &mut Ctx<'_, '_, Ncrypt>, status: u32, on_key: bool) -> Result<Reply, End> {
    if on_key {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(status))
}

