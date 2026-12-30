//! ncrypt の鍵の関数。ゲストから値を読み、[`sake_cng_core::ncrypt`] に答えを出させて書き戻す。

use sake_advapi32_core::random::Stream;
use sake::end::End;
use sake::guest::Va;
use sake::win::portable::{BufferListAt, HandleOut, PaddingAt};
use sake::win::Reply;
use sake::win::args::{Capacity, Flags};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_cng_core::ncrypt::agreement::{Agreeing, Deriving, Parameter};
use sake_cng_core::ncrypt::crypt::{Crypting, Direction, Gate, Given, OaepInfo, dangling_label};
use sake_cng_core::ncrypt::{Answer, Creation, Export, Flagged, Import, Opening, Signing, Verification};
use sake_cng_core::Output;
use sake_cng_core::storage::{INVALID_HANDLE, NULL_REF, SUCCESS};

use super::cases::NcryptCase;
use super::{Ncrypt, ObjectHandle, give_handle, refused_key_call, refused_provider};
use crate::cng_guest::{Refusal, bytes_at, give, key_name_at, name_at, pointer_at, pointers, room, seed, signed_input, word_at};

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

/// `NCryptEncrypt` と `NCryptDecrypt` の引数 (鍵、入力、大きさ、padding info、出力先、大きさ、要る大きさの出力先、旗)。
type CryptArguments = (ObjectHandle, Va, Capacity, PaddingAt, Va, Capacity, Va, Flags);

/// `NCryptEncrypt(鍵, 入力, 大きさ, padding info, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 後: [`crypt`] @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
pub(super) fn encrypt(ctx: &mut Ctx<'_, '_, Ncrypt>, arguments: CryptArguments) -> Result<Reply, End> {
    crypt(ctx, Direction::Encrypt, arguments)
}

/// `NCryptDecrypt(鍵, 入力, 大きさ, padding info, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 後: [`crypt`] @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
pub(super) fn decrypt(ctx: &mut Ctx<'_, '_, Ncrypt>, arguments: CryptArguments) -> Result<Reply, End> {
    crypt(ctx, Direction::Decrypt, arguments)
}

/// 暗号化と復号の共通の道。
///
/// # 契約
/// - 拒む: 読めないもの、[`sake_cng_core::ncrypt::NcryptKeys::crypt`] の拒むもの、測っていない旗と padding info の組、書けない出力先は
///   `Unsupported`
/// - 後: [`sake_cng_core::ncrypt::crypt`] の順の答えを書く。鍵のハンドルなら最後のエラーは 0 @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
fn crypt(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    direction: Direction,
    (ObjectHandle(handle), input, input_length, padding, out, length, result, Flags(flags)): CryptArguments,
) -> Result<Reply, End> {
    let api = match direction {
        Direction::Encrypt => "NCryptEncrypt",
        Direction::Decrypt => "NCryptDecrypt",
    };
    let unmeasured = refusal(api, NcryptCase::UnmeasuredCrypt);
    let width = padding.width();
    let padding = padding.at();
    let info = match ctx.dll().keys.gate(Flagged { handle, flags }, padding.get() != 0) {
        Gate::Refused { status, on_key } => return on_key_status(ctx, status, on_key),
        Gate::Unmeasured => return Err(unmeasured.end()),
        Gate::Unread if padding.get() == 0 => Given::Null,
        Gate::Unread => Given::Unread,
        Gate::Oaep => {
            let fields = pointers(width);
            let name = pointer_at(ctx, unmeasured, padding, width)?;
            let label = pointer_at(ctx, unmeasured, Va::new(fields.after_one(padding.get())), width)?;
            let size = Capacity(word_at(ctx, unmeasured, Va::new(fields.after_two(padding.get())))?);
            if label.get() == 0 && size.0 != 0 {
                let status = dangling_label(flags).ok_or(unmeasured.end())?;
                return on_key_status(ctx, status, true);
            }
            let hash = name_at(ctx, unmeasured, name)?;
            Given::Oaep(OaepInfo { hash, label: bytes_at(ctx, unmeasured, label, size)? })
        }
    };
    if result.get() == 0 || input.get() == 0 {
        return on_key_status(ctx, NULL_REF, true);
    }
    let input = bytes_at(ctx, unmeasured, input, input_length)?;
    let seed = match direction {
        Direction::Encrypt => seed(Stream::KeyStorage, &mut ctx.dll_mut().randoms),
        Direction::Decrypt => [0; 32],
    };
    let request = Crypting { direction, flags, input: &input, info: &info, room: room(out, length) };
    let answer = ctx.dll().keys.crypt(handle, request, seed).ok_or(unmeasured.end())?;
    answered(ctx, unmeasured, answer, (out, result))
}

/// 何も書かない答え。`on_key` (鍵のハンドル) なら最後のエラーを 0 にする。
fn on_key_status(ctx: &mut Ctx<'_, '_, Ncrypt>, status: u32, on_key: bool) -> Result<Reply, End> {
    if on_key {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(status))
}

/// `NCryptSecretAgreement(秘密の鍵, 相手の鍵, 値の出力先, 旗)`。
///
/// # 契約
/// - 拒む: 二つとも鍵なのに NULL の出力先、[`sake_cng_core::ncrypt::NcryptKeys::agree`] の拒むもの、書けない出力先は `Unsupported`
/// - 後: agree の答え。成功は値のハンドルを書き、鍵を二つ指していれば最後のエラーは 0 @test(sake::guests ncryptecdh::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 値を置いた後で書けずに止まる
pub(super) fn secret_agreement(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(private), ObjectHandle(public), out, Flags(flags)): (ObjectHandle, ObjectHandle, HandleOut, Flags),
) -> Result<Reply, End> {
    const API: &str = "NCryptSecretAgreement";
    let unmeasured = refusal(API, NcryptCase::UnmeasuredAgreement);
    if ctx.dll().keys.holds(private) && ctx.dll().keys.holds(public) && out.at().get() == 0 {
        return Err(unmeasured.end());
    }
    let agreed = ctx.dll_mut().keys.agree(Agreeing { private, public, flags }).ok_or(unmeasured.end())?;
    if let Some(secret) = agreed.secret {
        give_handle(ctx, API, out, secret)?;
    }
    on_key_status(ctx, agreed.status, agreed.on_keys)
}

/// NCryptBufferDesc `at` の中身。NULL なら空。
///
/// # 契約
/// - 拒む: 読めないもの、64 を超える数は `Unsupported`
/// - 後: 並びの順の種類と中身 @test(sake::guests ncryptecdh::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
fn parameters_at(ctx: &mut Ctx<'_, '_, Ncrypt>, unmeasured: Refusal, list: BufferListAt) -> Result<Vec<Parameter>, End> {
    let (at, width) = (list.at(), list.width());
    let mut parameters = Vec::new();
    if at.get() == 0 {
        return Ok(parameters);
    }
    let count = word_at(ctx, unmeasured, Va::new(at.get().wrapping_add(4)))?;
    if count > PARAMETER_LIMIT {
        return Err(unmeasured.end());
    }
    let mut buffer = pointer_at(ctx, unmeasured, Va::new(at.get().wrapping_add(8)), width)?.get();
    for _ in 0..count {
        let length = Capacity(word_at(ctx, unmeasured, Va::new(buffer))?);
        let kind = word_at(ctx, unmeasured, Va::new(buffer.wrapping_add(4)))?;
        let value = pointer_at(ctx, unmeasured, Va::new(buffer.wrapping_add(8)), width)?;
        parameters.push(Parameter { kind, value: bytes_at(ctx, unmeasured, value, length)? });
        buffer = pointers(width).after_buffer(buffer);
    }
    Ok(parameters)
}

/// `NCryptDeriveKey(値, 方式, 引数, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 読めないもの、[`sake_cng_core::ncrypt::NcryptKeys::derive`] の拒むもの、書けない出力先は `Unsupported`
/// - 後: derive の答えを書く。最後のエラーは変えない @test(sake::guests ncryptecdh::the_default_host_matches_windows)
pub(super) fn derive_key(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(secret), kdf, list, out, length, result, Flags(flags)): (ObjectHandle, Va, BufferListAt, Va, Capacity, Va, Flags),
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

