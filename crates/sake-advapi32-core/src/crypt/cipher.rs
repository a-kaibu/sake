//! RC4 の鍵の CryptDeriveKey・CryptEncrypt・CryptDecrypt と、鍵の種類を問わない CryptGetKeyParam・CryptDestroyKey。計算は
//! [`crate::key`]。答えの表は guest/cryptrc4.golden (Windows 実機)。

use sake_winapi::args::{AlgorithmId, Bool32, Capacity, Flags, Hcrypt, InfoClass};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::state::{AnyKey, Class, Held};
use super::{Crypto, Receiver, Stop, TRUE, finish, refusal, unmeasured};
use crate::cases::Advapi32Case;
use crate::key::{Param, Rc4Key, Request, cipher_flags};

#[cfg(test)]
mod tests;

/// `CryptDeriveKey(提供者, アルゴリズム, ハッシュ, 旗, 受け取り先)`。
///
/// # 契約
/// - 拒む: 開いていない提供者とハッシュ、[`Request::shape`] の測っていない組
/// - 後: ハッシュを終わらせて (値を取り出して) 鍵のハンドルを書いて TRUE (最後のエラーは変えない)。提供者・ハッシュ・受け取り先の
///   NULL は ERROR_INVALID_PARAMETER で、アルゴリズムと旗の断りは 0 を書いて FALSE @test(a_message_survives_any_cut) @test(sake::guests cryptrc4::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、書けない受け取り先。
pub fn crypt_derive_key(crypto: Crypto<'_>, args: (Hcrypt, AlgorithmId, Hcrypt, Flags, WordOut)) -> Result<Answer, Halt> {
    finish(derive(crypto, args))
}

/// [`crypt_derive_key`] の中身。
fn derive(mut crypto: Crypto<'_>, (provider, algorithm, hash, flags, out): (Hcrypt, AlgorithmId, Hcrypt, Flags, WordOut)) -> Result<Answer, Stop> {
    crypto.maker(provider, out)?;
    crypto.state.keyed_hash(hash)?;
    let shape = match (Request { algorithm: algorithm.0, flags: flags.0 }).shape() {
        Ok(shape) => shape,
        Err(refused) => {
            let stop = refusal(refused, Advapi32Case::OtherKeyAlgorithm);
            if matches!(stop, Stop::Told(_)) {
                crypto.guest.write(out.at(), &out.encoded(0))?;
            }
            return Err(stop);
        }
    };
    let (_, hashing) = crypto.state.hash(hash)?;
    let key = Rc4Key::derive(shape, &hashing.value());
    crypto.hand_out(out, Held::Key { provider: provider.0, key: Box::new(key) })
}

/// 暗号化と復号の共通の引数。
#[derive(Clone, Copy)]
struct Cipher {
    /// 鍵。
    key: Hcrypt,
    /// 平文を足すハッシュ (無ければ NULL)。
    hash: Hcrypt,
    /// 旗。
    flags: Flags,
    /// データの番地。
    data: Va,
    /// データの大きさの番地。
    size: Va,
    /// 最後の塊か。
    last: bool,
}

impl Cipher {
    /// 鍵と旗を確かめて、データの大きさを読む。
    fn length(self, crypto: &mut Crypto<'_>) -> Result<u32, Stop> {
        crypto.state.rc4(self.key)?;
        cipher_flags(self.flags.0).map_err(|refused| refusal(refused, Advapi32Case::CryptFlags))?;
        if self.size.get() == 0 {
            return Err(unmeasured(Advapi32Case::CryptNullArgument));
        }
        crypto.word(self.size)
    }

    /// 鍵の列を `data` に重ね、最後の塊なら始めに戻す。
    fn run(self, crypto: &mut Crypto<'_>, data: &mut [u8]) -> Result<(), Stop> {
        let key = crypto.state.rc4(self.key)?;
        key.apply(data);
        if self.last {
            key.rewind();
        }
        Ok(())
    }

    /// ハッシュに `plain` を足す。値を取り出した後のハッシュは NTE_BAD_HASH_STATE。
    fn add(self, crypto: &mut Crypto<'_>, plain: &[u8]) -> Result<(), Stop> {
        if self.hash.0 == 0 {
            return Ok(());
        }
        let (_, hashing) = crypto.state.keyed_hash(self.hash)?;
        if hashing.finished() {
            return Err(Stop::Told(WinError::BAD_HASH_STATE));
        }
        hashing.add(plain);
        Ok(())
    }
}

/// `CryptEncrypt(鍵, ハッシュ, 最後の塊か, 旗, データ, 大きさ, 受け取り先の大きさ)`。
///
/// # 契約
/// - 拒む: 開いていない鍵とハッシュ、測っていない旗、大きさの NULL、ハッシュのあるデータの NULL
/// - 後: データが NULL なら大きさを答えて TRUE。ハッシュに平文を足し (終わったハッシュは NTE_BAD_HASH_STATE で何も
///   変えない)、受け取り先が足りなければ ERROR_MORE_DATA で FALSE、足りれば暗号にして TRUE (最後のエラーは
///   変えない)。最後の塊なら列を始めに戻す @test(a_message_survives_any_cut) @test(a_short_receiver_only_rewinds) @test(sake::guests cryptrc4::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読み書きできない番地。
pub fn crypt_encrypt(mut crypto: Crypto<'_>, (key, hash, last, flags, data, size, room): (Hcrypt, Hcrypt, Bool32, Flags, Va, Va, Capacity)) -> Result<Answer, Halt> {
    finish(encrypt(&mut crypto, Cipher { key, hash, flags, data, size, last: last.0 != 0 }, room))
}

/// [`crypt_encrypt`] の中身。
fn encrypt(crypto: &mut Crypto<'_>, call: Cipher, Capacity(room): Capacity) -> Result<Answer, Stop> {
    let length = call.length(crypto)?;
    if call.data.get() == 0 {
        if call.hash.0 != 0 {
            return Err(unmeasured(Advapi32Case::CryptNullArgument));
        }
        call.run(crypto, &mut [])?;
        return Ok(Answer::new(TRUE));
    }
    let mut bytes = crypto.bytes(call.data, length)?;
    call.add(crypto, &bytes)?;
    if room < length {
        call.run(crypto, &mut [])?;
        return Err(Stop::Told(WinError::MORE_DATA));
    }
    call.run(crypto, &mut bytes)?;
    crypto.guest.write(call.data, &bytes)?;
    Ok(Answer::new(TRUE))
}

/// `CryptDecrypt(鍵, ハッシュ, 最後の塊か, 旗, データ, 大きさ)`。
///
/// # 契約
/// - 拒む: 開いていない鍵とハッシュ、測っていない旗、大きさとデータの NULL
/// - 後: 大きさ 0 の最後の塊は NTE_BAD_LEN で FALSE (列は戻さない)。他はその場で復号して、最後の塊なら列を始めに戻し、
///   ハッシュに平文を足して (終わったハッシュは NTE_BAD_HASH_STATE で FALSE) TRUE で最後のエラーは 0 @test(a_message_survives_any_cut) @test(sake::guests cryptrc4::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読み書きできない番地。
pub fn crypt_decrypt(mut crypto: Crypto<'_>, (key, hash, last, flags, data, size): (Hcrypt, Hcrypt, Bool32, Flags, Va, Va)) -> Result<Answer, Halt> {
    finish(decrypt(&mut crypto, Cipher { key, hash, flags, data, size, last: last.0 != 0 }))
}

/// [`crypt_decrypt`] の中身。
fn decrypt(crypto: &mut Crypto<'_>, call: Cipher) -> Result<Answer, Stop> {
    let length = call.length(crypto)?;
    if call.data.get() == 0 {
        return Err(unmeasured(Advapi32Case::CryptNullArgument));
    }
    if length == 0 && call.last {
        return Err(Stop::Told(WinError::BAD_LEN));
    }
    let mut bytes = crypto.bytes(call.data, length)?;
    call.run(crypto, &mut bytes)?;
    crypto.guest.write(call.data, &bytes)?;
    call.add(crypto, &bytes)?;
    Ok(Answer::fail(WinError::SUCCESS, TRUE))
}

/// `CryptGetKeyParam(鍵, 項目, 受け取り先, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない鍵と、測っていない項目
/// - 後: 項目の値を受け取り先へ渡す。大きさの NULL は ERROR_INVALID_PARAMETER、0 でない旗は NTE_BAD_FLAGS、知らない項目は
///   NTE_BAD_TYPE、その鍵に無い項目は NTE_NOT_FOUND で FALSE @test(parameters_refuse_in_order) @test(sake::guests cryptrc4::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読み書きできない番地。
pub fn crypt_get_key_param(mut crypto: Crypto<'_>, args: (Hcrypt, InfoClass, Va, Va, Flags)) -> Result<Answer, Halt> {
    finish(param(&mut crypto, args))
}

/// [`crypt_get_key_param`] の中身。
fn param(crypto: &mut Crypto<'_>, (key, which, data, size, flags): (Hcrypt, InfoClass, Va, Va, Flags)) -> Result<Answer, Stop> {
    let param = match crypto.state.key(key)? {
        AnyKey::Rc4(key) => key.param(which.0),
        AnyKey::Public(key) => key.param(which.0),
        AnyKey::Private(key) => key.param(which.0),
    };
    if size.get() == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    if flags.0 != 0 {
        return Err(Stop::Told(WinError::BAD_FLAGS));
    }
    match param {
        Param::Value(value) => crypto.deliver(Receiver { data, size }, &value),
        Param::BadType => Err(Stop::Told(WinError::BAD_TYPE)),
        Param::NotFound => Err(Stop::Told(WinError::NTE_NOT_FOUND)),
        Param::Unmeasured => Err(unmeasured(Advapi32Case::OtherKeyParam)),
    }
}

/// `CryptDestroyKey(鍵)`。
///
/// # 契約
/// - 拒む: 開いていない鍵
/// - 後: 鍵を閉じて TRUE (最後のエラーは変えない)。NULL は ERROR_INVALID_PARAMETER で FALSE @test(closed_handles_never_answer) @test(sake::guests cryptrc4::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn crypt_destroy_key(crypto: Crypto<'_>, (key,): (Hcrypt,)) -> Result<Answer, Halt> {
    finish(crypto.state.close(key, Class::Key))
}
