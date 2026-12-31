//! TLS のサーバーの証明書の、用途と有効期間。

use crate::cert::file_time;
use crate::der::{OID, Reader, SEQUENCE, oid_text};
use crate::signed::Certificate;

/// id-ce-extKeyUsage。
const EXTENDED_KEY_USAGE: &str = "2.5.29.37";
/// id-kp-serverAuth と anyExtendedKeyUsage。
const SERVING: [&str; 2] = ["1.3.6.1.5.5.7.3.1", "2.5.29.37.0"];
/// 1601-01-01 から 1970-01-01 までの秒数。
const UNIX_EPOCH: u64 = 11_644_473_600;
/// FILETIME の一秒。
const SECOND: u64 = 10_000_000;

/// サーバーの認証に使える証明書か。拡張キー使用法が無ければどの用途にも使える。
///
/// # 契約
/// - 後: 拡張があれば serverAuth か anyExtendedKeyUsage を含むときだけ真 @test(a_certificate_serves_when_its_usages_say_so)
#[must_use]
pub fn serves(certificate: &Certificate<'_>) -> bool {
    for extension in &certificate.extensions {
        if extension.oid == EXTENDED_KEY_USAGE && !lists_serving(extension.value) {
            return false;
        }
    }
    true
}

/// 用途の OID の並び `value` がサーバーの認証を含むか。
fn lists_serving(value: &[u8]) -> bool {
    let Some(listed) = Reader::new(value).expect(SEQUENCE) else {
        return false;
    };
    let mut usages = Reader::new(listed.body);
    while let Some(usage) = usages.expect(OID) {
        if oid_text(usage.body).is_some_and(|oid| SERVING.contains(&oid.as_str())) {
            return true;
        }
    }
    false
}

/// 有効期間 (1970 年からの秒、両端を含む)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// 始まり。
    pub from: u64,
    /// 終わり。
    pub until: u64,
}

impl Window {
    /// 証明書の有効期間。時刻が読めなければ `None`。1970 年より前の時刻は 1970 年とする。
    ///
    /// # 契約
    /// - 後: notBefore と notAfter の秒 @test(windows_overlap_and_clamp)
    #[must_use]
    pub fn of(certificate: &Certificate<'_>) -> Option<Window> {
        let seconds = |time| Some((file_time(time)? / SECOND).saturating_sub(UNIX_EPOCH));
        Some(Window { from: seconds(certificate.not_before)?, until: seconds(certificate.not_after)? })
    }

    /// 二つの期間の重なり (重ならなければ始まりが終わりより後になる)。
    ///
    /// # 契約
    /// - 後: 重なりに入る時刻は両方に入る @test(windows_overlap_and_clamp)
    #[must_use]
    pub fn and(self, other: Window) -> Window {
        Window { from: self.from.max(other.from), until: self.until.min(other.until) }
    }

    /// `now` が期間の中か。
    ///
    /// # 契約
    /// - 後: 両端を含む @test(windows_overlap_and_clamp)
    #[must_use]
    pub const fn holds(self, now: u64) -> bool {
        self.from <= now && now <= self.until
    }

    /// `now` に一番近い期間の中の時刻。
    ///
    /// # 契約
    /// - 後: 空でない期間では中の時刻 @test(windows_overlap_and_clamp)
    #[must_use]
    pub fn nearest(self, now: u64) -> u64 {
        now.max(self.from).min(self.until)
    }
}

#[cfg(test)]
mod tests;
