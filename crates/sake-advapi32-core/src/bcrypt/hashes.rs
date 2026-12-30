//! bcrypt のハッシュの関数。ハンドルの表と計算は [`sake_cng_core::hashing`]。

use sake_cng_core::SUCCESS;
use sake_cng_core::hashing::{property, property_status};
use sake_num::host_len;
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use super::calls::{AlgorithmHandle, BcryptCase, View, refused};
use crate::pieces::Data;

#[cfg(test)]
mod tests;

sake_winapi::word_args! {
    u32, std::convert::identity;
    /// ハッシュのハンドル (BCRYPT_HASH_HANDLE)。
    HashHandle,
}
sake_winapi::portable_low!(HashHandle);

/// 測っていないハッシュの使い方。
const CASE: BcryptCase = BcryptCase::UnmeasuredHashUse;

/// `BCryptGetProperty(提供者, 名前, 入れ物, 大きさ, 結果の大きさ, 旗)`。
///
/// # 契約
/// - 拒む: ハッシュの提供者でないハンドル、測っていない名前と旗、書けない出力先は `Refused`
/// - 後: 結果の大きさに 4 を書き、入れ物があって足りれば値を書く。足りなければ STATUS_BUFFER_TOO_SMALL @test(sake::guests x64bcrypt::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_property(mut view: View<'_>, (AlgorithmHandle(handle), name, out, room, result, Flags(flags)): (AlgorithmHandle, Va, Va, Capacity, Va, Flags)) -> Result<Answer, Halt> {
    let (mut cng, state) = view.parts(CASE);
    let name = cng.name_at(name)?;
    let provider = state.hashes.provider(handle).ok_or_else(|| refused(CASE))?;
    let value = name.as_deref().and_then(|name| property(provider, name));
    let Some(value) = value.filter(|_| flags == 0 && result.get() != 0) else { return Err(refused(CASE)) };
    let status = property_status((out.get() != 0).then_some(room.0));
    cng.write(result, &4_u32.to_le_bytes())?;
    if status == SUCCESS && out.get() != 0 {
        cng.write(out, &value.to_le_bytes())?;
    }
    Ok(Answer::new(status))
}

/// `BCryptCreateHash(提供者, ハンドルの出力先, オブジェクト, その大きさ, 鍵, その大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 旗が 0 でない、オブジェクトの番地と大きさの片方だけ、ハッシュの提供者でないハンドル、提供者の種類と合わない鍵、
///   書けない出力先は `Refused`
/// - 後: 新しいハッシュのハンドルを書いて STATUS_SUCCESS。オブジェクトの中身は使わない @test(sake::guests x64bcrypt::the_default_host_matches_windows)
/// - 失敗: ハッシュを作った後で書けずに止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn create_hash(mut view: View<'_>, (AlgorithmHandle(handle), out, object, object_len, secret, secret_len, Flags(flags)): (AlgorithmHandle, HandleOut, Va, Capacity, Va, Capacity, Flags)) -> Result<Answer, Halt> {
    if flags != 0 || out.at().get() == 0 || (object.get() == 0) != (object_len.0 == 0) {
        return Err(refused(CASE));
    }
    let (mut cng, state) = view.parts(CASE);
    let secret = if secret.get() == 0 { None } else { Some(cng.bytes_at(secret, secret_len)?) };
    let hash = state.hashes.create(handle, secret.as_deref()).ok_or_else(|| refused(CASE))?;
    cng.write(out.at(), &out.encoded(hash))?;
    Ok(Answer::new(SUCCESS))
}

/// `BCryptHashData(ハッシュ, データ, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 旗が 0 でない、使っていないハンドル、読めないデータは `Refused`
/// - 後: [`sake_cng_core::hashing::Hashes::add`] の答え @test(sake::guests x64bcrypt::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn hash_data(mut view: View<'_>, (HashHandle(handle), data, length, Flags(flags)): (HashHandle, Va, Capacity, Flags)) -> Result<Answer, Halt> {
    if flags != 0 || (data.get() == 0 && length.0 != 0) {
        return Err(refused(CASE));
    }
    let (mut cng, state) = view.parts(CASE);
    // 大きさに決まりは無いので区切って読んで足す (0 バイトでもハンドルは確かめる)。
    let mut status = SUCCESS;
    for piece in (Data { at: data.get(), length: length.0 }).pieces() {
        let bytes = cng.bytes_at(Va::new(piece.at), Capacity(piece.length))?;
        status = state.hashes.add(handle, &bytes).ok_or_else(|| refused(CASE))?;
        if status != SUCCESS {
            break;
        }
    }
    Ok(Answer::new(status))
}

/// `BCryptFinishHash(ハッシュ, 出力先, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 旗が 0 でない、出力先が NULL、使っていないハンドル、書けない出力先は `Refused`
/// - 後: [`sake_cng_core::hashing::Hashes::finish`] の答え。成功なら値を書く @test(sake::guests x64bcrypt::the_default_host_matches_windows)
/// - 失敗: 取り出した後で書けずに止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn finish_hash(mut view: View<'_>, (HashHandle(handle), out, length, Flags(flags)): (HashHandle, Va, Capacity, Flags)) -> Result<Answer, Halt> {
    if flags != 0 || out.get() == 0 {
        return Err(refused(CASE));
    }
    let (mut cng, state) = view.parts(CASE);
    let (status, value) = state.hashes.finish(handle, host_len(length.0)).ok_or_else(|| refused(CASE))?;
    if status == SUCCESS {
        cng.write(out, &value)?;
    }
    Ok(Answer::new(status))
}

/// `BCryptDestroyHash(ハッシュ)`。
///
/// # 契約
/// - 拒む: 使っていないハンドルは `Refused`
/// - 後: 忘れて STATUS_SUCCESS @test(sake::guests x64bcrypt::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn destroy_hash(view: View<'_>, (HashHandle(handle),): (HashHandle,)) -> Result<Answer, Halt> {
    let status = view.state.hashes.destroy(handle).ok_or_else(|| refused(CASE))?;
    Ok(Answer::new(status))
}
