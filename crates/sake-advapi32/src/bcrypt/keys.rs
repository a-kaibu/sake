//! 公開鍵の API: `BCryptImportKeyPair`・`BCryptVerifySignature`・`BCryptExportKey`・`BCryptDestroyKey`。
//! ゲストから値を読み、[`sake_cng_core`] に答えを出させて書き戻す。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{Capacity, Flags};
use sake::win::ctx::Ctx;
use sake_advapi32_core::bcrypt::SUCCESS;
use sake_cng_core::{BUFFER_TOO_SMALL, Hash, INVALID_HANDLE, INVALID_PARAMETER, Padding, PublicKey, blob_type};

use super::cases::BcryptCase;
use super::{AlgorithmHandle, Bcrypt, name_at};

sake::word_args! {
    u32, std::convert::identity;
    /// 鍵のハンドル (BCRYPT_KEY_HANDLE)。
    KeyHandle,
}

/// 読むバイト列の上限 (これより長いものは測っていない)。
const BYTES_LIMIT: usize = 1 << 16;
/// BCRYPT_NO_KEY_VALIDATION。
const NO_KEY_VALIDATION: u32 = 8;
/// 読み込みが拒む旗。
const BAD_IMPORT_FLAG: u32 = 1;

/// `at` から `len` バイトを読む。
///
/// # 契約
/// - 拒む: 読めないか長すぎれば `Unsupported`
/// - 後: 読んだバイト列。長さ 0 なら番地を読まない @test(sake::guests bcryptkey::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地と長さはどの値でも (ゲストのメモリを読むだけ)
fn bytes_at(ctx: &mut Ctx<'_, '_, Bcrypt>, api: &'static str, case: BcryptCase, at: Va, len: Capacity) -> Result<Vec<u8>, End> {
    let len = host_len(len.0);
    if len == 0 {
        return Ok(Vec::new());
    }
    if len > BYTES_LIMIT {
        return Err(unsupported(api, case));
    }
    match abi::read_vec(ctx.process(), ctx.env(), at, len).or_fault()? {
        Ok(bytes) => Ok(bytes),
        Err(_) => Err(unsupported(api, case)),
    }
}

/// `at` の語を読む。
fn word_at(ctx: &mut Ctx<'_, '_, Bcrypt>, api: &'static str, case: BcryptCase, at: Va) -> Result<u32, End> {
    let bytes = bytes_at(ctx, api, case, at, Capacity(4))?;
    let Some(word) = bytes.first_chunk::<4>() else { return Err(unsupported(api, case)) };
    Ok(u32::from_le_bytes(*word))
}

fn write(ctx: &mut Ctx<'_, '_, Bcrypt>, api: &'static str, case: BcryptCase, at: Va, bytes: &[u8]) -> Result<(), End> {
    match abi::write_bytes(ctx.process(), ctx.env(), at, bytes).or_fault()? {
        Ok(()) => Ok(()),
        Err(_) => Err(unsupported(api, case)),
    }
}

/// `BCryptImportKeyPair(提供者, 包む鍵, 並びの種類, 鍵の出力先, 並び, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 公開鍵の提供者でないハンドル、包む鍵、測っていない旗と並び、書けない出力先は `Unsupported`
/// - 後: 提供者が NULL なら STATUS_INVALID_HANDLE、種類が NULL か旗が 1 なら STATUS_INVALID_PARAMETER。他は [`PublicKey::import`] の答えで、成功ならだけ鍵を書く @test(sake::guests bcryptkey::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 鍵を置いた後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn import_key_pair(ctx: &mut Ctx<'_, '_, Bcrypt>, (AlgorithmHandle(handle), wrap, kind, out, input, length, Flags(flags)): (AlgorithmHandle, Va, Va, Va, Va, Capacity, Flags)) -> Result<Reply, End> {
    const API: &str = "BCryptImportKeyPair";
    const CASE: BcryptCase = BcryptCase::UnmeasuredImport;
    if handle == 0 {
        return Ok(Reply::Return(INVALID_HANDLE));
    }
    let algorithm = ctx.dll().keys.algorithm(handle).ok_or(unsupported(API, CASE))?;
    if wrap.get() != 0 || out.get() == 0 {
        return Err(unsupported(API, CASE));
    }
    let Some(kind) = name_at(ctx, API, kind)? else { return Ok(Reply::Return(INVALID_PARAMETER)) };
    match flags {
        0 | NO_KEY_VALIDATION => {}
        BAD_IMPORT_FLAG => return Ok(Reply::Return(INVALID_PARAMETER)),
        _ => return Err(unsupported(API, CASE)),
    }
    if input.get() == 0 && length.0 != 0 {
        return Err(unsupported(API, CASE));
    }
    let blob = bytes_at(ctx, API, CASE, input, length)?;
    let answer = PublicKey::import(algorithm, blob_type(&kind), &blob).ok_or(unsupported(API, CASE))?;
    let key = match answer {
        Ok(key) => key,
        Err(status) => return Ok(Reply::Return(status)),
    };
    let key = ctx.dll_mut().keys.add(key).ok_or(unsupported(API, BcryptCase::KeysExhausted))?;
    write(ctx, API, CASE, out, &key.to_le_bytes())?;
    Ok(Reply::Return(SUCCESS))
}

/// padding info `at` を、旗の言う形で読む。
///
/// # 契約
/// - 拒む: 読めないもの、測っていないハッシュの名前、名前が NULL の PSS は `Unsupported`
/// - 後: NULL なら無し。BCRYPT_PAD_PKCS1 と BCRYPT_PAD_PSS はその形、他の旗は読まない @test(sake::guests bcryptkey::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地と旗はどの値でも (ゲストのメモリを読むだけ)
fn padding_at(ctx: &mut Ctx<'_, '_, Bcrypt>, at: Va, flags: u32) -> Result<Padding, End> {
    const API: &str = "BCryptVerifySignature";
    const CASE: BcryptCase = BcryptCase::UnmeasuredVerify;
    if at.get() == 0 {
        return Ok(Padding::None);
    }
    if flags != 2 && flags != 8 {
        return Ok(Padding::Unread);
    }
    let name = Va::new(word_at(ctx, API, CASE, at)?);
    let hash = match name_at(ctx, API, name)? {
        Some(name) => Some(Hash::named(&name).ok_or(unsupported(API, CASE))?),
        None => None,
    };
    if flags == 2 {
        return Ok(Padding::Pkcs1(hash));
    }
    let hash = hash.ok_or(unsupported(API, CASE))?;
    let salt = host_len(word_at(ctx, API, CASE, Va::new(at.get().wrapping_add(4)))?);
    Ok(Padding::Pss { hash, salt })
}

/// `BCryptVerifySignature(鍵, padding info, ハッシュ, 大きさ, 署名, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 渡していない鍵と、[`PublicKey::verify`] が拒む使い方は `Unsupported`
/// - 後: [`PublicKey::verify`] の答え @test(sake::guests bcryptkey::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn verify_signature(ctx: &mut Ctx<'_, '_, Bcrypt>, (KeyHandle(handle), padding, hash, hash_length, signature, signature_length, Flags(flags)): (KeyHandle, Va, Va, Capacity, Va, Capacity, Flags)) -> Result<Reply, End> {
    const API: &str = "BCryptVerifySignature";
    const CASE: BcryptCase = BcryptCase::UnmeasuredVerify;
    if ctx.dll().keys.key(handle).is_none() {
        return Err(unsupported(API, BcryptCase::UnknownKey));
    }
    let padding = padding_at(ctx, padding, flags)?;
    let hash = bytes_at(ctx, API, CASE, hash, hash_length)?;
    let signature = bytes_at(ctx, API, CASE, signature, signature_length)?;
    let key = ctx.dll().keys.key(handle).ok_or(unsupported(API, BcryptCase::UnknownKey))?;
    let status = key.verify(padding, flags, &hash, &signature).ok_or(unsupported(API, CASE))?;
    Ok(Reply::Return(status))
}

/// `BCryptExportKey(鍵, 包む鍵, 並びの種類, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 渡していない鍵、包む鍵、NULL の種類か大きさの出力先、0 でない旗、[`PublicKey::export`] が拒む種類、書けない出力先は `Unsupported`
/// - 後: [`PublicKey::export`] が並びを返せば大きさを書き、出力先が NULL でなく足りれば並びも書く。足りなければ STATUS_BUFFER_TOO_SMALL。他は何も書かずその答え @test(sake::guests bcryptkey::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn export_key(ctx: &mut Ctx<'_, '_, Bcrypt>, (KeyHandle(handle), wrap, kind, out, length, result, Flags(flags)): (KeyHandle, Va, Va, Va, Capacity, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "BCryptExportKey";
    const CASE: BcryptCase = BcryptCase::UnmeasuredExport;
    if wrap.get() != 0 || result.get() == 0 || flags != 0 {
        return Err(unsupported(API, CASE));
    }
    let Some(kind) = name_at(ctx, API, kind)? else { return Err(unsupported(API, CASE)) };
    let key = ctx.dll().keys.key(handle).ok_or(unsupported(API, BcryptCase::UnknownKey))?;
    let blob = match key.export(blob_type(&kind)).ok_or(unsupported(API, CASE))? {
        Ok(blob) => blob.to_vec(),
        Err(status) => return Ok(Reply::Return(status)),
    };
    let Ok(needed) = u32::try_from(blob.len()) else { return Err(unsupported(API, CASE)) };
    write(ctx, API, CASE, result, &needed.to_le_bytes())?;
    if out.get() == 0 {
        return Ok(Reply::Return(SUCCESS));
    }
    if length.0 < needed {
        return Ok(Reply::Return(BUFFER_TOO_SMALL));
    }
    write(ctx, API, CASE, out, &blob)?;
    Ok(Reply::Return(SUCCESS))
}

/// `BCryptDestroyKey(鍵)`。
///
/// # 契約
/// - 拒む: 渡していないか壊した鍵は `Unsupported`
/// - 後: NULL なら STATUS_INVALID_HANDLE、他は鍵を捨てて STATUS_SUCCESS @test(sake::guests bcryptkey::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を変えた後で止まることは無い
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn destroy_key(ctx: &mut Ctx<'_, '_, Bcrypt>, (KeyHandle(handle),): (KeyHandle,)) -> Result<Reply, End> {
    const API: &str = "BCryptDestroyKey";
    if handle == 0 {
        return Ok(Reply::Return(INVALID_HANDLE));
    }
    if !ctx.dll_mut().keys.destroy(handle) {
        return Err(unsupported(API, BcryptCase::UnknownKey));
    }
    Ok(Reply::Return(SUCCESS))
}
