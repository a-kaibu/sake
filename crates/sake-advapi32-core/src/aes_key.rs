//! 暗号のサービスの AES の鍵: `CryptDeriveKey` の鍵の作り方と、塊の連鎖と詰め物。
//!
//! 全て Windows 実機 (guest/cryptaes.golden) で、PROV_RSA_AES の CRYPT_VERIFYCONTEXT の提供者で測った。
//! - 鍵は、MD5 と SHA-1 ではハッシュの値を 64 バイトに 0 で延ばして 0x36 と 0x5C を重ねた二つの並びを、同じハッシュに通して
//!   つないだ初めの分。他のハッシュではハッシュの値の初めの分。
//! - 始めは CBC で初期の並びは 0、詰め物は PKCS #5。CRYPT_MODE_ECB と CRYPT_MODE_CFB (1 バイトずつ) に変えられる。
//! - 暗号化と復号は連鎖を別々に持ち、最後の塊で初期の並びに戻る。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use crate::key::Refused;

mod key;
#[cfg(test)]
mod tests;

pub use key::AesKey;

/// 塊の長さ (バイト)。
pub const BLOCK: usize = 16;

/// 一つの塊。
pub type Block = [u8; BLOCK];

/// CRYPT_EXPORTABLE。
const EXPORTABLE: u32 = 1;
/// CRYPT_CREATE_SALT (AES の鍵に塩は付かない)。
const CREATE_SALT: u32 = 4;
/// CRYPT_NO_SALT。
const NO_SALT: u32 = 0x10;
/// CRYPT_SERVER。
const SERVER: u32 = 0x400;
/// 断ると測った下位の旗。
const REFUSED_FLAG: u32 = 2;

/// AES の鍵の長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Bits {
    /// CALG_AES_128。
    B128,
    /// CALG_AES_192。
    B192,
    /// CALG_AES_256。
    B256,
}

impl Bits {
    /// ALG_ID `algorithm` の長さ。
    ///
    /// # 契約
    /// - 拒む: AES の番号でなければ `None`
    /// - 後: 番号の長さ @test(requests_follow_the_flags)
    #[must_use]
    pub const fn of(algorithm: u32) -> Option<Bits> {
        match algorithm {
            0x660E => Some(Bits::B128),
            0x660F => Some(Bits::B192),
            0x6610 => Some(Bits::B256),
            _ => None,
        }
    }

    /// ALG_ID。
    ///
    /// # 契約
    /// - 後: [`Bits::of`] の逆 @test(requests_follow_the_flags)
    #[must_use]
    pub const fn id(self) -> u32 {
        match self {
            Bits::B128 => 0x660E,
            Bits::B192 => 0x660F,
            Bits::B256 => 0x6610,
        }
    }

    /// 鍵の長さ (バイト)。
    ///
    /// # 契約
    /// - 後: 名前のビット数を 8 で割った値 @test(requests_follow_the_flags)
    #[must_use]
    pub const fn bytes(self) -> u8 {
        match self {
            Bits::B128 => 16,
            Bits::B192 => 24,
            Bits::B256 => 32,
        }
    }

    /// 旗 `flags` の鍵を取り出せるか。
    ///
    /// # 契約
    /// - 拒む: CRYPT_USER_PROTECTED と、上位 16 ビットが 0 でも鍵の長さでもない旗は [`Refused::Flags`]、他の旗は測っていない
    /// - 後: CRYPT_EXPORTABLE があれば真 @test(requests_follow_the_flags)
    pub fn exportable(self, flags: u32) -> Result<bool, Refused> {
        let low = flags & 0xFFFF;
        if low & !(EXPORTABLE | CREATE_SALT | NO_SALT | SERVER) != 0 {
            return Err(if low == REFUSED_FLAG { Refused::Flags } else { Refused::Unmeasured });
        }
        let asked = flags >> 16;
        if asked != 0 && asked != u32::from(self.bytes()).wrapping_mul(8) {
            return Err(Refused::Flags);
        }
        Ok(low & EXPORTABLE != 0)
    }
}

/// 連鎖のしかた (KP_MODE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Mode {
    /// CRYPT_MODE_CBC。
    Cbc,
    /// CRYPT_MODE_ECB。
    Ecb,
    /// CRYPT_MODE_CFB (1 バイトずつ)。
    Cfb,
}

impl Mode {
    /// KP_MODE の値。
    ///
    /// # 契約
    /// - 後: CBC 1・ECB 2・CFB 4 @test(messages_round_trip)
    #[must_use]
    pub const fn id(self) -> u32 {
        match self {
            Mode::Cbc => 1,
            Mode::Ecb => 2,
            Mode::Cfb => 4,
        }
    }
}

/// 復号した最後の塊の詰め物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unpadded {
    /// 大きさに書く値 (全体の長さから最後のバイトを引く。崩れた詰め物では 32 ビットで回る)。
    pub size: u32,
    /// 受け取り先に書く平文のバイト数。
    pub written: u32,
    /// 詰め物が正しいか。
    pub good: bool,
}

/// 復号した最後の平文 `plain` の詰め物。
///
/// # 契約
/// - 前: `plain` は空でない
/// - 後: 大きさは長さから最後のバイトを引いた値で、書くのは最後の (端の) 塊より手前の全部と、その値の下位 4 ビットの分。
///   長さが塊の倍数で詰め物が正しい (1 から 16 の同じ値がその数だけ) なら、どちらも詰め物を除いた長さ @test(padding_is_removed_as_windows_does)
#[must_use]
pub fn unpadded(plain: &[u8]) -> Unpadded {
    let length = u32::try_from(plain.len()).unwrap_or(u32::MAX);
    let last = *plain.last().absent(Absent::PastEnd, &0);
    let size = length.wrapping_sub(u32::from(last));
    let written = (length.saturating_sub(1) / 16).saturating_mul(16).saturating_add(size & 15);
    let good = (1..=16).contains(&last) && plain.iter().rev().take(usize::from(last)).all(|&byte| byte == last);
    Unpadded { size, written, good }
}

/// 平文に PKCS #5 の詰め物を足した並び。
///
/// # 契約
/// - 後: 長さは `plain` より長い最小の塊の倍数で、足したバイトはどれもその数 @test(messages_round_trip)
#[must_use]
pub fn padded(mut plain: Vec<u8>) -> Vec<u8> {
    let add = BLOCK.saturating_sub(plain.len() % BLOCK);
    let byte = u8::try_from(add).unwrap_or(u8::MAX);
    plain.extend(core::iter::repeat_n(byte, add));
    plain
}
