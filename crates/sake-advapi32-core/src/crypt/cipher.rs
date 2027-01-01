//! 共通の鍵の CryptEncrypt・CryptDecrypt と CryptDestroyKey。鍵を作るのは [`super::derive`]、項目は [`super::params`]。RC4 の列は
//! [`crate::key`]、AES の塊は [`super::blocks`]。答えの表は guest/cryptrc4.golden と guest/cryptaes.golden (Windows 実機)。

use sake_winapi::args::{Bool32, Capacity, Flags, Hcrypt};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::state::{Class, Symmetric};
use super::{Crypto, Stop, TRUE, finish, refusal, unmeasured};
use crate::cases::Advapi32Case;
use crate::key::cipher_flags;

#[cfg(test)]
mod tests;

/// 暗号化と復号の共通の引数。
#[derive(Clone, Copy)]
pub(super) struct Cipher {
    /// 鍵。
    pub(super) key: Hcrypt,
    /// 平文を足すハッシュ (無ければ NULL)。
    pub(super) hash: Hcrypt,
    /// 旗。
    pub(super) flags: Flags,
    /// データの番地。
    pub(super) data: Va,
    /// データの大きさの番地。
    pub(super) size: Va,
    /// 最後の塊か。
    pub(super) last: bool,
}

impl Cipher {
    /// 鍵と旗を確かめて、データの大きさを読む。
    fn length(self, crypto: &mut Crypto<'_>) -> Result<u32, Stop> {
        match crypto.state.symmetric(self.key)?.1 {
            Symmetric::Rc4(_) => cipher_flags(self.flags.0).map_err(|refused| refusal(refused, Advapi32Case::CryptFlags))?,
            Symmetric::Aes(_) if self.flags.0 == 0 => {}
            Symmetric::Aes(_) => return Err(unmeasured(Advapi32Case::CryptFlags)),
        }
        if self.size.get() == 0 {
            return Err(unmeasured(Advapi32Case::CryptNullArgument));
        }
        crypto.word(self.size)
    }

    /// 鍵の列を `data` に重ね、最後の塊なら始めに戻す。
    fn stream(self, crypto: &mut Crypto<'_>, data: &mut [u8]) -> Result<(), Stop> {
        let key = crypto.state.rc4_of(self.key)?;
        key.apply(data);
        if self.last {
            key.rewind();
        }
        Ok(())
    }

    /// ハッシュに `plain` を足す。値を取り出した後のハッシュは NTE_BAD_HASH_STATE。
    pub(super) fn add(self, crypto: &mut Crypto<'_>, plain: &[u8]) -> Result<(), Stop> {
        if self.hash.0 == 0 {
            return Ok(());
        }
        let suite = crypto.state.symmetric(self.key)?.0;
        let hashing = crypto.state.hash_for(suite, self.hash)?;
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
    if matches!(crypto.state.symmetric(call.key)?.1, Symmetric::Aes(_)) {
        return call.seal_blocks(crypto, length, room);
    }
    if call.data.get() == 0 {
        if call.hash.0 != 0 {
            return Err(unmeasured(Advapi32Case::CryptNullArgument));
        }
        call.stream(crypto, &mut [])?;
        return Ok(Answer::new(TRUE));
    }
    let mut bytes = crypto.bytes(call.data, length)?;
    call.add(crypto, &bytes)?;
    if room < length {
        call.stream(crypto, &mut [])?;
        return Err(Stop::Told(WinError::MORE_DATA));
    }
    call.stream(crypto, &mut bytes)?;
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
    if matches!(crypto.state.symmetric(call.key)?.1, Symmetric::Aes(_)) {
        return call.open_blocks(crypto, length);
    }
    if call.data.get() == 0 {
        return Err(unmeasured(Advapi32Case::CryptNullArgument));
    }
    if length == 0 && call.last {
        return Err(Stop::Told(WinError::BAD_LEN));
    }
    let mut bytes = crypto.bytes(call.data, length)?;
    call.stream(crypto, &mut bytes)?;
    crypto.guest.write(call.data, &bytes)?;
    call.add(crypto, &bytes)?;
    Ok(Answer::fail(WinError::SUCCESS, TRUE))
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
