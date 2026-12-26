//! bcrypt のハッシュの関数。ハンドルの表と計算は [`sake_cng_core::hashing`]。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{Capacity, Flags};
use sake::win::ctx::Ctx;
use sake_cng_core::hashing::{property, property_status};
use sake_cng_core::SUCCESS;

use super::cases::BcryptCase;
use super::{AlgorithmHandle, Bcrypt, HashHandle};
use crate::cng_guest::{Refusal, bytes_at, name_at};

/// 一度に読むバイト数。
const PIECE: u32 = 1 << 16;

fn refusal(api: &'static str) -> Refusal {
    Refusal { api, case: BcryptCase::UnmeasuredHashUse.into() }
}

/// `at` に `bytes` を書く。
fn put(ctx: &mut Ctx<'_, '_, Bcrypt>, api: &'static str, at: Va, bytes: &[u8]) -> Result<(), End> {
    match abi::write_bytes(ctx.process(), ctx.env(), at, bytes).or_fault()? {
        Ok(()) => Ok(()),
        Err(_) => Err(refusal(api).end()),
    }
}

/// `BCryptGetProperty(提供者, 名前, 入れ物, 大きさ, 結果の大きさ, 旗)`。
///
/// # 契約
/// - 拒む: ハッシュの提供者でないハンドル、測っていない名前と旗、書けない出力先は `Unsupported`
/// - 後: 結果の大きさに 4 を書き、入れ物があって足りれば値を書く。足りなければ STATUS_BUFFER_TOO_SMALL @test(sake::guests x64bcrypt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn get_property(ctx: &mut Ctx<'_, '_, Bcrypt>, (AlgorithmHandle(handle), name, out, room, result, Flags(flags)): (AlgorithmHandle, Va, Va, Capacity, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "BCryptGetProperty";
    let name = name_at(ctx, refusal(API), name)?;
    let provider = ctx.dll().hashes.provider(handle).ok_or(unsupported(API, BcryptCase::UnmeasuredHashUse))?;
    let value = name.as_deref().and_then(|name| property(provider, name));
    let Some(value) = value.filter(|_| flags == 0 && result.get() != 0) else { return Err(refusal(API).end()) };
    let status = property_status((out.get() != 0).then_some(room.0));
    put(ctx, API, result, &4_u32.to_le_bytes())?;
    if status == SUCCESS && out.get() != 0 {
        put(ctx, API, out, &value.to_le_bytes())?;
    }
    Ok(Reply::Return(status))
}

/// `BCryptCreateHash(提供者, ハンドルの出力先, オブジェクト, その大きさ, 鍵, その大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 旗が 0 でない、オブジェクトの番地と大きさの片方だけ、ハッシュの提供者でないハンドル、提供者の種類と合わない鍵、
///   書けない出力先は `Unsupported`
/// - 後: 新しいハッシュのハンドルを書いて STATUS_SUCCESS。オブジェクトの中身は使わない @test(sake::guests x64bcrypt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハッシュを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn create_hash(ctx: &mut Ctx<'_, '_, Bcrypt>, (AlgorithmHandle(handle), out, object, object_len, secret, secret_len, Flags(flags)): (AlgorithmHandle, Va, Va, Capacity, Va, Capacity, Flags)) -> Result<Reply, End> {
    const API: &str = "BCryptCreateHash";
    if flags != 0 || out.get() == 0 || (object.get() == 0) != (object_len.0 == 0) {
        return Err(refusal(API).end());
    }
    let secret = if secret.get() == 0 { None } else { Some(bytes_at(ctx, refusal(API), secret, secret_len)?) };
    let hash = ctx.dll_mut().hashes.create(handle, secret.as_deref()).ok_or(unsupported(API, BcryptCase::UnmeasuredHashUse))?;
    put(ctx, API, out, &hash.to_le_bytes())?;
    Ok(Reply::Return(SUCCESS))
}

/// `BCryptHashData(ハッシュ, データ, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 旗が 0 でない、使っていないハンドル、読めないデータは `Unsupported`
/// - 後: [`sake_cng_core::hashing::Hashes::add`] の答え @test(sake::guests x64bcrypt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 足した後で止まることは無い
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn hash_data(ctx: &mut Ctx<'_, '_, Bcrypt>, (HashHandle(handle), data, length, Flags(flags)): (HashHandle, Va, Capacity, Flags)) -> Result<Reply, End> {
    const API: &str = "BCryptHashData";
    if flags != 0 || (data.get() == 0 && length.0 != 0) {
        return Err(refusal(API).end());
    }
    // 大きさに決まりは無いので、[`PIECE`] ずつ読んで足す (0 バイトでもハンドルは確かめる)。
    let mut at = data;
    let mut left = length.0;
    loop {
        let piece = left.min(PIECE);
        let bytes = bytes_at(ctx, refusal(API), at, Capacity(piece))?;
        let status = ctx.dll_mut().hashes.add(handle, &bytes).ok_or(unsupported(API, BcryptCase::UnmeasuredHashUse))?;
        left = left.saturating_sub(piece);
        if left == 0 || status != SUCCESS {
            return Ok(Reply::Return(status));
        }
        at = Va::new(at.get().wrapping_add(PIECE));
    }
}

/// `BCryptFinishHash(ハッシュ, 出力先, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 旗が 0 でない、出力先が NULL、使っていないハンドル、書けない出力先は `Unsupported`
/// - 後: [`sake_cng_core::hashing::Hashes::finish`] の答え。成功なら値を書く @test(sake::guests x64bcrypt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn finish_hash(ctx: &mut Ctx<'_, '_, Bcrypt>, (HashHandle(handle), out, length, Flags(flags)): (HashHandle, Va, Capacity, Flags)) -> Result<Reply, End> {
    const API: &str = "BCryptFinishHash";
    if flags != 0 || out.get() == 0 {
        return Err(refusal(API).end());
    }
    let (status, value) = ctx.dll_mut().hashes.finish(handle, host_len(length.0)).ok_or(unsupported(API, BcryptCase::UnmeasuredHashUse))?;
    if status == SUCCESS {
        put(ctx, API, out, &value)?;
    }
    Ok(Reply::Return(status))
}

/// `BCryptDestroyHash(ハッシュ)`。
///
/// # 契約
/// - 拒む: 使っていないハンドルは `Unsupported`
/// - 後: 忘れて STATUS_SUCCESS @test(sake::guests x64bcrypt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を変えた後で止まることは無い
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn destroy_hash(ctx: &mut Ctx<'_, '_, Bcrypt>, (HashHandle(handle),): (HashHandle,)) -> Result<Reply, End> {
    let status = ctx.dll_mut().hashes.destroy(handle).ok_or(unsupported("BCryptDestroyHash", BcryptCase::UnmeasuredHashUse))?;
    Ok(Reply::Return(status))
}
