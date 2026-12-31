//! INTERNET_OPTION_SECURITY_FLAGS と、HttpOpenRequest の旗の INTERNET_FLAG_IGNORE_CERT_*。
//!
//! Windows 実機で測った (docs/measured/wininet.md)。

use sake_net_core::inet::outbound::Checks;
use sake_save::Save;

/// SECURITY_FLAG_IGNORE_WRONG_USAGE。
const WRONG_USAGE: u32 = 0x0200;
/// SECURITY_FLAG_IGNORE_UNKNOWN_CA。
const UNKNOWN_CA: u32 = 0x0100;
/// SECURITY_FLAG_IGNORE_CERT_CN_INVALID。INTERNET_FLAG_IGNORE_CERT_CN_INVALID と同じ値。
const CN_INVALID: u32 = 0x1000;
/// SECURITY_FLAG_IGNORE_CERT_DATE_INVALID。INTERNET_FLAG_IGNORE_CERT_DATE_INVALID と同じ値。
const DATE_INVALID: u32 = 0x2000;
/// 覚えるビット (失効の確かめと弱い署名の無視を含む)。
const KEPT: u32 = 0x0001_3380;
/// TLS の返事を受けた要求の旗 (SECURITY_FLAG_SECURE と 128 ビットの暗号の印)。
const SECURED: u32 = 0x2000_0001;

/// 要求の INTERNET_OPTION_SECURITY_FLAGS の指定。覚えるビットだけを持つ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Mask(u32);

impl Mask {
    /// `InternetSetOption` の値 `set` を足した指定。指定は足すだけで消えない。
    ///
    /// # 契約
    /// - 後: 覚えるビットだけが足される @test(set_flags_accumulate)
    #[must_use]
    pub const fn adding(self, set: u32) -> Mask {
        Mask(self.0 | (set & KEPT))
    }

    /// HttpOpenRequest の旗 `flags` の名前と期限の無視を足した指定 (要求を送るときに足す)。
    ///
    /// # 契約
    /// - 後: 名前と期限の無視だけ @test(set_flags_accumulate)
    #[must_use]
    pub const fn opened(self, flags: u32) -> Mask {
        self.adding(flags & (CN_INVALID | DATE_INVALID))
    }

    /// この指定の要求が相手に求めない検査。
    ///
    /// # 契約
    /// - 後: ビットごとに一つの検査 @test(set_flags_accumulate)
    #[must_use]
    pub const fn ignored(self) -> Checks {
        Checks { issuer: self.0 & UNKNOWN_CA != 0, usage: self.0 & WRONG_USAGE != 0, date: self.0 & DATE_INVALID != 0, name: self.0 & CN_INVALID != 0 }
    }

    /// 問い合わせが答える旗。`secured` は TLS の返事を受けたか。
    ///
    /// # 契約
    /// - 後: 指定と、TLS の返事の印 @test(security_flags_follow_a_secure_response)
    #[must_use]
    pub const fn reported(self, secured: bool) -> u32 {
        if secured { self.0 | SECURED } else { self.0 }
    }
}
