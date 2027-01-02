//! AES の鍵の CryptEncrypt と CryptDecrypt: 長さと受け取り先の確かめと、詰め物。塊の計算は [`crate::aes_key`]。

use sake_num::host_len;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::cipher::Cipher;
use super::state::Symmetric;
use super::{Crypto, Stop, TRUE, unmeasured};
use crate::aes_key::{AesKey, Mode, padded, unpadded};
use crate::cases::Advapi32Case;

/// 塊の長さ。
const BLOCK: u32 = 16;

impl Cipher {
    /// AES の鍵を借りる。
    fn aes<'a>(self, crypto: &'a mut Crypto<'_>) -> Result<&'a mut AesKey, Stop> {
        match crypto.state.symmetric(self.key)?.1 {
            Symmetric::Aes(key) => Ok(key),
            Symmetric::Rc4(_) => Err(unmeasured(Advapi32Case::OtherAesUse)),
        }
    }

    /// `length` バイトの平文の CryptEncrypt。受け取り先の大きさは `room`。
    ///
    /// 途中の塊で塊の倍数でない長さは、切り上げた大きさを書いて NTE_BAD_DATA。足りない受け取り先は要る大きさを書いて
    /// ERROR_MORE_DATA で、最後の塊なら連鎖を初期の並びに戻す。大きさの問い合わせ (データが NULL) は何も変えない。
    pub(super) fn seal_blocks(self, crypto: &mut Crypto<'_>, length: u32, room: u32) -> Result<Answer, Stop> {
        let whole = length & !BLOCK.wrapping_sub(1);
        if !self.last && length != whole {
            crypto.guest.write_words(self.size, &[whole.saturating_add(BLOCK)])?;
            return Err(Stop::Told(WinError::BAD_DATA));
        }
        let need = if self.last { whole.checked_add(BLOCK).ok_or_else(|| unmeasured(Advapi32Case::OtherAesUse))? } else { length };
        if self.data.get() == 0 {
            if self.hash.0 != 0 {
                return Err(unmeasured(Advapi32Case::CryptNullArgument));
            }
            crypto.guest.write_words(self.size, &[need])?;
            return Ok(Answer::new(TRUE));
        }
        if room < need {
            if self.hash.0 != 0 {
                return Err(unmeasured(Advapi32Case::OtherAesUse));
            }
            if self.last {
                self.aes(crypto)?.rewind();
            }
            crypto.guest.write_words(self.size, &[need])?;
            return Err(Stop::Told(WinError::MORE_DATA));
        }
        let mut bytes = crypto.bytes(self.data, length)?;
        self.add(crypto, &bytes)?;
        if self.last {
            bytes = padded(bytes);
        }
        self.aes(crypto)?.seal(&mut bytes, self.last);
        crypto.guest.write(self.data, &bytes)?;
        crypto.guest.write_words(self.size, &[need])?;
        Ok(Answer::new(TRUE))
    }

    /// `length` バイトの暗号文の CryptDecrypt。
    ///
    /// 大きさ 0 の最後の塊は NTE_BAD_LEN、塊の倍数でない長さは CBC と ECB では NTE_BAD_DATA で、CFB の塊より短い最後の塊では
    /// ERROR_MORE_DATA。どれもデータと大きさを変えず、大きさ 0 の他は最後の塊なら連鎖を初期の並びに戻す。CFB の他の長さは
    /// 復号する。最後の塊の詰め物は [`unpadded`] の答えのとおりに書く。
    pub(super) fn open_blocks(self, crypto: &mut Crypto<'_>, length: u32) -> Result<Answer, Stop> {
        if self.data.get() == 0 {
            return Err(unmeasured(Advapi32Case::CryptNullArgument));
        }
        if length == 0 && self.last {
            return Err(Stop::Told(WinError::BAD_LEN));
        }
        if !length.is_multiple_of(BLOCK) {
            let key = self.aes(crypto)?;
            let refused = match key.mode() {
                Mode::Cbc | Mode::Ecb => Some(WinError::BAD_DATA),
                Mode::Cfb if self.last && length < BLOCK => Some(WinError::MORE_DATA),
                Mode::Cfb => None,
            };
            if let Some(error) = refused {
                if self.last {
                    key.rewind();
                }
                return Err(Stop::Told(error));
            }
        }
        let mut bytes = crypto.bytes(self.data, length)?;
        self.aes(crypto)?.open(&mut bytes, self.last);
        if !self.last {
            crypto.guest.write(self.data, &bytes)?;
            self.add(crypto, &bytes)?;
            return Ok(Answer::fail(WinError::SUCCESS, TRUE));
        }
        let plain = unpadded(&bytes);
        bytes.truncate(host_len(plain.written));
        crypto.guest.write(self.data, &bytes)?;
        crypto.guest.write_words(self.size, &[plain.size])?;
        if !plain.good {
            return if self.hash.0 == 0 { Err(Stop::Told(WinError::BAD_DATA)) } else { Err(unmeasured(Advapi32Case::OtherAesUse)) };
        }
        self.add(crypto, &bytes)?;
        Ok(Answer::fail(WinError::SUCCESS, TRUE))
    }
}
