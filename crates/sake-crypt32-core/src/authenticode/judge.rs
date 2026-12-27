//! `WinVerifyTrust` の戻り値: 署名の確かめ、信頼するルート、有効期間。

use super::timestamp::stamp;
use super::{Checked, check};
use crate::cert::file_time;
use crate::der::{OID, Reader, SEQUENCE, oid_text};
use crate::roots;
use crate::signed::{self, Certificate};

/// `WinVerifyTrust` の戻り値。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// ERROR_SUCCESS。
    Trusted,
    /// TRUST_E_NOSIGNATURE。
    NoSignature,
    /// TRUST_E_SUBJECT_FORM_UNKNOWN。
    UnknownForm,
    /// TRUST_E_BAD_DIGEST。
    BadDigest,
    /// TRUST_E_CERT_SIGNATURE。
    BadCertificate,
    /// CERT_E_UNTRUSTEDROOT。
    UntrustedRoot,
}

/// extKeyUsage。
const EXTENDED_USAGE: &str = "2.5.29.37";
/// id-kp-codeSigning。
const CODE_SIGNING: &str = "1.3.6.1.5.5.7.3.3";
/// 時刻の証明を使わせない用途 (lifetime signing)。
const LIFETIME_SIGNING: &str = "1.3.6.1.4.1.311.10.3.13";

/// 判定した戻り値と、署名が合ったか (読み込まれる DLL が変わる)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Judged {
    /// `WinVerifyTrust` の戻り値。
    pub status: Status,
    /// 署名者と発行者の署名まで確かめたか。
    pub chained: bool,
}

/// 拡張の用途の一覧。用途の拡張が無ければ空。
fn usages(certificate: &Certificate<'_>) -> Vec<String> {
    let Some(extension) = certificate.extensions.iter().find(|e| e.oid == EXTENDED_USAGE) else { return Vec::new() };
    let Some(list) = Reader::new(extension.value).expect(SEQUENCE) else { return Vec::new() };
    let mut list = Reader::new(list.body);
    std::iter::from_fn(|| oid_text(list.expect(OID)?.body)).collect()
}

fn valid_at(chain: &[Certificate<'_>], time: u64) -> bool {
    chain.iter().all(|c| matches!((file_time(c.not_before), file_time(c.not_after)), (Some(from), Some(to)) if from <= time && time <= to))
}

/// 信頼するルートに届く鎖 `chain` の署名が、今 `now` で通るか。通らない形の戻り値は測っていないので `None`。
fn accepted(file: &[u8], chain: &[Certificate<'_>], now: u64) -> Option<()> {
    let usage = usages(chain.first()?);
    if !usage.iter().any(|u| u == CODE_SIGNING) {
        return None;
    }
    let data = signed::embedded(file).and_then(signed::signed_data)?;
    let [signer] = data.signers.as_slice() else { return None };
    let time = match stamp(signer).ok()? {
        Some(stamp) if !usage.iter().any(|u| u == LIFETIME_SIGNING) => {
            (roots::anchored(&stamp.chain)? && valid_at(&stamp.chain, stamp.time)).then_some(stamp.time)?
        }
        Some(_) | None => now,
    };
    valid_at(chain, time).then_some(())
}

/// ファイル `file` の `WinVerifyTrust` の戻り値。`now` は今の時刻 (FILETIME の値)。測っていない形なら `None`。
#[must_use]
pub fn judge(file: &[u8], now: u64) -> Option<Judged> {
    let refused = |status| Some(Judged { status, chained: false });
    match check(file) {
        Checked::Unsigned => refused(Status::NoSignature),
        Checked::UnknownForm => refused(Status::UnknownForm),
        Checked::BadDigest => refused(Status::BadDigest),
        Checked::BadCertificate => refused(Status::BadCertificate),
        Checked::Unmeasured => None,
        Checked::Chain(chain) => {
            let status = if roots::anchored(&chain)? {
                accepted(file, &chain, now)?;
                Status::Trusted
            } else {
                let top = chain.last()?;
                (top.issuer == top.subject).then_some(Status::UntrustedRoot)?
            };
            Some(Judged { status, chained: true })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Judged, Status, judge};
    use crate::fixture;
    use proptest::prelude::*;

    proptest! {
        /// 試験のルートは一覧に無いので、時刻によらず信頼しない。
        #[test]
        fn an_unlisted_root_is_untrusted_at_any_time(now in any::<u64>()) {
            for name in ["SIGNED", "CHAINED"] {
                prop_assert_eq!(judge(&fixture::bytes(name), now), Some(Judged { status: Status::UntrustedRoot, chained: true }));
            }
        }

        #[test]
        fn bytes_that_are_not_an_image_are_never_trusted(bytes in proptest::collection::vec(any::<u8>(), 0..100), now in any::<u64>()) {
            prop_assert!(judge(&bytes, now).is_none_or(|judged| judged.status != Status::Trusted));
        }
    }
}
