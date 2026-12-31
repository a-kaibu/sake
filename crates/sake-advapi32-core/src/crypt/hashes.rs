//! ハッシュの CryptCreateHash・CryptHashData・CryptGetHashParam・CryptDestroyHash。答えの表は guest/cryptmd5.golden (Windows 実機)。

use sake_winapi::args::{AlgorithmId, Capacity, Flags, Hcrypt, InfoClass};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::digest::{Algorithm, Hashing, refused_everywhere};
use super::state::{Class, Held};
use super::{Crypto, Receiver, Room, Stop, TRUE, finish, unmeasured};
use crate::cases::Advapi32Case;

#[cfg(test)]
mod tests;

/// HP_ALGID・HP_HASHVAL・HP_HASHSIZE。
const HP_ALGID: u32 = 1;
const HP_HASHVAL: u32 = 2;
const HP_HASHSIZE: u32 = 4;

/// 旗 0 だけを測った関数の、旗の確かめ。
fn no_flags(Flags(flags): Flags) -> Result<(), Stop> {
    if flags == 0 { Ok(()) } else { Err(unmeasured(Advapi32Case::CryptFlags)) }
}

/// `CryptCreateHash(提供者, 種類, 鍵, 旗, 受け取り先)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、測っていない種類、鍵、0 でない旗
/// - 後: 空のハッシュのハンドルを書いて TRUE。最後のエラーはプロセスの最初の成功だけが 0 にし、他は変えない。提供者の持たない種類は NTE_BAD_ALGID で FALSE。NULL の提供者は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptsha2::the_default_host_matches_windows) @test(a_hash_does_not_see_how_the_data_was_cut) @test(sake::guests cryptmd5::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、書けない受け取り先。
pub fn crypt_create_hash(crypto: Crypto<'_>, args: (Hcrypt, AlgorithmId, Hcrypt, Flags, WordOut)) -> Result<Answer, Halt> {
    finish(create(crypto, args))
}

/// [`crypt_create_hash`] の中身。
fn create(mut crypto: Crypto<'_>, (provider, alg, key, flags, out): (Hcrypt, AlgorithmId, Hcrypt, Flags, WordOut)) -> Result<Answer, Stop> {
    let other = || unmeasured(Advapi32Case::OtherHashAlgorithm);
    let algorithm = Algorithm::of(alg.0);
    if key.0 != 0 || (algorithm.is_none() && !refused_everywhere(alg.0)) {
        return Err(other());
    }
    no_flags(flags)?;
    let suite = crypto.state.provider(provider)?;
    let algorithm = algorithm.filter(|&algorithm| suite.hashes(algorithm)).ok_or(Stop::Told(WinError::BAD_ALGID))?;
    crypto.hand_out_first(out, Held::Hash { provider: provider.0, hashing: Hashing::new(algorithm) })
}

/// `CryptHashData(ハッシュ, データ, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 0 でない旗、開いていないハッシュ
/// - 後: データを足して TRUE (大きさ 0 は番地も状態も見ない。最後のエラーは変えない)。値を取り出した後の 0 でない大きさは NTE_BAD_HASH_STATE で FALSE。NULL のハッシュは ERROR_INVALID_PARAMETER で FALSE @test(a_hash_does_not_see_how_the_data_was_cut) @test(sake::guests cryptmd5::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読めないデータ。
pub fn crypt_hash_data(crypto: Crypto<'_>, args: (Hcrypt, Va, Capacity, Flags)) -> Result<Answer, Halt> {
    finish(add(crypto, args))
}

/// [`crypt_hash_data`] の中身。
fn add(mut crypto: Crypto<'_>, (hash, data, size, flags): (Hcrypt, Va, Capacity, Flags)) -> Result<Answer, Stop> {
    no_flags(flags)?;
    let (_, hashing) = crypto.state.hash(hash)?;
    if size.0 == 0 {
        return Ok(Answer::new(TRUE));
    }
    if hashing.finished() {
        return Err(Stop::Told(WinError::BAD_HASH_STATE));
    }
    let bytes = crypto.bytes(data, size.0)?;
    let (_, hashing) = crypto.state.hash(hash)?;
    hashing.add(&bytes);
    Ok(Answer::new(TRUE))
}

/// `CryptGetHashParam(ハッシュ, 項目, 受け取り先, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 0 でない旗、開いていないハッシュ、HP_ALGID・HP_HASHVAL・HP_HASHSIZE でない項目
/// - 後: 種類・値・長さを受け取り先へ渡し、大きさの番地に要る大きさを書く。値を渡せたときだけ、もうデータを足せなくなる。最後のエラーは足りないときだけ ERROR_MORE_DATA で、他は変えない。NULL のハッシュは ERROR_INVALID_PARAMETER で FALSE @test(only_a_delivered_value_ends_the_hash) @test(sake::guests cryptmd5::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読み書きできない番地。
pub fn crypt_get_hash_param(crypto: Crypto<'_>, args: (Hcrypt, InfoClass, Va, Va, Flags)) -> Result<Answer, Halt> {
    finish(param(crypto, args))
}

/// [`crypt_get_hash_param`] の中身。
fn param(mut crypto: Crypto<'_>, (hash, which, data, size, flags): (Hcrypt, InfoClass, Va, Va, Flags)) -> Result<Answer, Stop> {
    no_flags(flags)?;
    if !matches!(which.0, HP_ALGID | HP_HASHSIZE | HP_HASHVAL) {
        return Err(unmeasured(Advapi32Case::OtherHashParam));
    }
    let to = Receiver { data, size };
    let (_, hashing) = crypto.state.hash(hash)?;
    let algorithm = hashing.algorithm();
    match which.0 {
        HP_ALGID => crypto.deliver(to, &algorithm.id().to_le_bytes()),
        HP_HASHSIZE => crypto.deliver(to, &algorithm.size().to_le_bytes()),
        _ => {
            let need = algorithm.size();
            let room = crypto.room(to, need)?;
            if room == Room::Write {
                let (_, hashing) = crypto.state.hash(hash)?;
                let value = hashing.value();
                crypto.guest.write(data, &value)?;
            }
            crypto.sized(size, need, room)
        }
    }
}

/// `CryptDestroyHash(ハッシュ)`。
///
/// # 契約
/// - 拒む: 開いていないハッシュ
/// - 後: ハッシュを閉じて TRUE (最後のエラーは変えない)。NULL は ERROR_INVALID_PARAMETER で FALSE @test(closed_handles_never_answer) @test(sake::guests cryptmd5::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn crypt_destroy_hash(crypto: Crypto<'_>, (hash,): (Hcrypt,)) -> Result<Answer, Halt> {
    finish(crypto.state.close(hash, Class::Hash))
}
