//! `CryptGenKey` の引数と、作る鍵の形。

use sake_save::Save;

use crate::key::Refused;

/// AT_KEYEXCHANGE と AT_SIGNATURE。
const AT_KEYEXCHANGE: u32 = 1;
const AT_SIGNATURE: u32 = 2;
/// CALG_RSA_SIGN と CALG_RSA_KEYX。
const RSA_SIGN: u32 = 0x2400;
const RSA_KEYX: u32 = 0xA400;
/// 断ると測った、鍵でないアルゴリズムの番号。
const NOT_KEYS: [u32; 3] = [0, 3, 0x8003];
/// CRYPT_EXPORTABLE。
const EXPORTABLE: u32 = 1;
/// CRYPT_USER_PROTECTED (確認の画面の無い提供者は断る)。
const USER_PROTECTED: u32 = 2;
/// 断ると測った意味の無い旗。
const REFUSED_FLAG: u32 = 0x100;
/// 鍵の長さの旗の無いときの長さ (ビット)。
const DEFAULT_BITS: u32 = 1024;
/// 通る鍵の長さ (ビット)。
pub(crate) const BITS: core::ops::RangeInclusive<u32> = 384..=16_384;
/// 鍵の使い道。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Spec {
    /// 鍵交換。
    Exchange,
    /// 署名。
    Signature,
}

impl Spec {
    /// `CryptGetUserKey`・`CryptSignHash` の鍵の番号 `number`。
    ///
    /// # 契約
    /// - 拒む: AT_KEYEXCHANGE と AT_SIGNATURE でなければ `None`
    /// - 後: その使い道 @test(requests_follow_the_flags)
    #[must_use]
    pub const fn of(number: u32) -> Option<Spec> {
        match number {
            AT_KEYEXCHANGE => Some(Spec::Exchange),
            AT_SIGNATURE => Some(Spec::Signature),
            _ => None,
        }
    }

    pub(super) const fn algorithm(self) -> u32 {
        match self {
            Spec::Exchange => RSA_KEYX,
            Spec::Signature => RSA_SIGN,
        }
    }
}

/// `CryptGenKey` の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Generation {
    /// アルゴリズムか鍵の番号。
    pub algorithm: u32,
    /// 旗 (上位 16 ビットは鍵の長さ)。
    pub flags: u32,
}

/// 作る鍵の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 使い道。
    pub spec: Spec,
    /// ビット数。
    pub(super) bits: u32,
    /// 取り出せるか。
    pub(super) exportable: bool,
}

/// `CryptGenKey` の断り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    /// [`Refused`] の番号。
    Refused(Refused),
    /// NTE_SILENT_CONTEXT。
    Silent,
}

impl Generation {
    /// 作る鍵の形。
    ///
    /// # 契約
    /// - 拒む: 0・3・CALG_MD5 は [`Refused::Algorithm`]、CRYPT_USER_PROTECTED は [`Denied::Silent`]、通らない長さと 0x100 は
    ///   [`Refused::Flags`]、他のアルゴリズムと旗は測っていない
    /// - 後: 冒頭の条件 @test(requests_follow_the_flags)
    pub fn plan(self) -> Result<Plan, Denied> {
        let spec = match self.algorithm {
            AT_KEYEXCHANGE | RSA_KEYX => Spec::Exchange,
            AT_SIGNATURE | RSA_SIGN => Spec::Signature,
            other if NOT_KEYS.contains(&other) => return Err(Denied::Refused(Refused::Algorithm)),
            _ => return Err(Denied::Refused(Refused::Unmeasured)),
        };
        let exportable = match self.flags & 0xFFFF {
            0 => false,
            EXPORTABLE => true,
            USER_PROTECTED => return Err(Denied::Silent),
            REFUSED_FLAG => return Err(Denied::Refused(Refused::Flags)),
            _ => return Err(Denied::Refused(Refused::Unmeasured)),
        };
        let bits = match self.flags >> 16 {
            0 => DEFAULT_BITS,
            bits => bits,
        };
        if !BITS.contains(&bits) || bits % 8 != 0 {
            return Err(Denied::Refused(Refused::Flags));
        }
        Ok(Plan { spec, bits, exportable })
    }
}
