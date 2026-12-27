//! 署名の確かめ。

use sake_save::Save;
use rsa::pkcs1v15::Pkcs1v15Sign;
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, Pss};
use sha1::Sha1;
use sha2::{Sha256, Sha384, Sha512};

use crate::blob::PublicKey;
use crate::rsa_key::{public_key, public_parts};
use crate::{Algorithm, INVALID_PARAMETER, INVALID_SIGNATURE, SUCCESS, ecc};

/// BCRYPT_PAD_PKCS1。
pub(crate) const PAD_PKCS1: u32 = 2;
/// BCRYPT_PAD_PSS。
pub(crate) const PAD_PSS: u32 = 8;

/// 署名の下のハッシュ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub enum Hash {
    /// "MD5"。
    #[save(1)]
    Md5,
    /// "SHA1"。
    #[save(2)]
    Sha1,
    /// "SHA256"。
    #[save(3)]
    Sha256,
    /// "SHA384"。
    #[save(4)]
    Sha384,
    /// "SHA512"。
    #[save(5)]
    Sha512,
}

impl Hash {
    /// `name` のハッシュ。測っていない名前は `None`。
    #[must_use]
    pub fn named(name: &[u16]) -> Option<Hash> {
        [("MD5", Hash::Md5), ("SHA1", Hash::Sha1), ("SHA256", Hash::Sha256), ("SHA384", Hash::Sha384), ("SHA512", Hash::Sha512)]
            .into_iter()
            .find_map(|(text, hash)| name.iter().copied().eq(text.encode_utf16()).then_some(hash))
    }

    /// ハッシュのバイト数。
    pub(crate) const fn size(self) -> usize {
        match self {
            Hash::Md5 => 16,
            Hash::Sha1 => 20,
            Hash::Sha256 => 32,
            Hash::Sha384 => 48,
            Hash::Sha512 => 64,
        }
    }

    /// PKCS#1 v1.5 の DigestInfo の、ハッシュの前の並び (RFC 8017 9.2)。
    pub(crate) const fn digest_info(self) -> &'static [u8] {
        match self {
            Hash::Md5 => &[0x30, 0x20, 0x30, 0x0c, 0x06, 0x08, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x02, 0x05, 0x05, 0x00, 0x04, 0x10],
            Hash::Sha1 => &[0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04, 0x14],
            Hash::Sha256 => &[0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05, 0x00, 0x04, 0x20],
            Hash::Sha384 => &[0x30, 0x41, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02, 0x05, 0x00, 0x04, 0x30],
            Hash::Sha512 => &[0x30, 0x51, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03, 0x05, 0x00, 0x04, 0x40],
        }
    }
}

/// 署名の詰め方 (dwFlags と padding info)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Padding {
    /// padding info が NULL。
    None,
    /// 旗が形を言わない padding info (読まない)。
    Unread,
    /// BCRYPT_PKCS1_PADDING_INFO。名前が NULL ならハッシュは無し。
    Pkcs1(Option<Hash>),
    /// BCRYPT_PSS_PADDING_INFO。
    Pss {
        /// ハッシュ。
        hash: Hash,
        /// 塩のバイト数。
        salt: usize,
    },
}

/// 鍵の種類に合わせて読んだ dwFlags。[`PublicKey::pad_flags`] だけが作る。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadFlags(pub(crate) u32);

/// padding info の形。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoForm {
    /// BCRYPT_PKCS1_PADDING_INFO。
    Pkcs1,
    /// BCRYPT_PSS_PADDING_INFO。
    Pss,
    /// 旗が形を言わないので読まない。
    Unread,
}

impl PadFlags {
    /// この旗で読む padding info の形。
    #[must_use]
    pub const fn info_form(self) -> InfoForm {
        match self.0 {
            PAD_PKCS1 => InfoForm::Pkcs1,
            PAD_PSS => InfoForm::Pss,
            _ => InfoForm::Unread,
        }
    }
}

/// ハッシュ `named` の PKCS#1 v1.5 の署名の形。名前が無ければ、DigestInfo を付けずにハッシュをそのまま使う。
pub(crate) fn pkcs1(named: Option<Hash>, hash: &[u8]) -> Pkcs1v15Sign {
    let prefix: &[u8] = match named {
        Some(named) => named.digest_info(),
        None => &[],
    };
    Pkcs1v15Sign { hash_len: Some(hash.len()), prefix: prefix.into() }
}

const fn status(holds: bool) -> u32 {
    if holds { SUCCESS } else { INVALID_SIGNATURE }
}

/// PKCS#1 v1.5 の RSA の署名一つ。
#[derive(Debug, Clone, Copy)]
pub struct Pkcs1Signature<'a> {
    /// 公開の指数。
    pub exponent: u32,
    /// 法 (ビッグエンディアン)。
    pub modulus: &'a [u8],
    /// DigestInfo の種類。無ければハッシュをそのまま署名したものとして確かめる。
    pub named: Option<Hash>,
    /// ハッシュの値。
    pub digest: &'a [u8],
    /// 署名 (ビッグエンディアン)。
    pub signature: &'a [u8],
}

impl Pkcs1Signature<'_> {
    /// 署名が合うか。読めない鍵の署名は合わない。
    ///
    /// # 契約
    /// - 後: 署名が合えば真 @test(sake::guests cryptrsa::the_default_host_matches_windows)
    #[must_use]
    pub fn holds(&self) -> bool {
        public_key(&self.exponent.to_be_bytes(), self.modulus).is_some_and(|key| key.verify(pkcs1(self.named, self.digest), self.digest, self.signature).is_ok())
    }
}

/// 楕円曲線の署名一つ。
#[derive(Debug, Clone, Copy)]
pub struct EcdsaSignature<'a> {
    /// 曲線。
    pub curve: crate::Curve,
    /// 公開鍵の点 (x と y を並べたもの。先頭の 04 は付けない)。
    pub point: &'a [u8],
    /// ハッシュの値。
    pub digest: &'a [u8],
    /// 署名 (r と s を曲線の大きさに揃えて並べたもの)。
    pub signature: &'a [u8],
}

impl EcdsaSignature<'_> {
    /// 署名が合うか。読めない鍵や署名は合わない。
    ///
    /// # 契約
    /// - 後: 署名が合えば真 @test(sake::guests bcryptsign::the_default_host_matches_windows)
    #[must_use]
    pub fn holds(&self) -> bool {
        ecc::prehash(self.curve, self.digest).is_some_and(|prehash| ecc::verify(self.curve, self.point, &prehash, self.signature))
    }
}

impl PublicKey {
    /// 呼び手の dwFlags `requested` の読み方。RSA の 0 は BCRYPT_PAD_PSS と同じで、楕円曲線はそのまま。
    ///
    /// # 契約
    /// - 後: RSA の 0 は PSS の旗、他は `requested` のまま @test(sake::guests bcryptsign::the_default_host_matches_windows)
    #[must_use]
    pub const fn pad_flags(&self, requested: u32) -> PadFlags {
        match (self.algorithm(), requested) {
            (Algorithm::Rsa, 0) => PadFlags(PAD_PSS),
            (Algorithm::Rsa | Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, _) => PadFlags(requested),
        }
    }

    /// `BCryptVerifySignature` の答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方 (空のハッシュ、P-521 の 66 バイトを超えるハッシュ、MD5 の PSS) は `None`
    /// - 後: 署名が合えば STATUS_SUCCESS、合わなければ STATUS_INVALID_SIGNATURE、旗・詰め方・長さの誤りと、長さの合う法以上の値の RSA の署名は STATUS_INVALID_PARAMETER @test(sake::guests bcryptkey::the_default_host_matches_windows) @test(sake::guests bcryptsign::the_default_host_matches_windows) @test(a_changed_signature_does_not_verify)
    #[must_use]
    pub fn verify(&self, padding: Padding, flags: PadFlags, hash: &[u8], signature: &[u8]) -> Option<u32> {
        if hash.is_empty() {
            return None;
        }
        match self.algorithm() {
            Algorithm::Rsa => self.verify_rsa(padding, flags, hash, signature),
            Algorithm::Ecdsa { curve } | Algorithm::Ecdh { curve } => {
                // 旗は 0 か BCRYPT_PAD_PKCS1 を受け、padding info は受けない。
                if (flags.0 != 0 && flags.0 != PAD_PKCS1) || padding != Padding::None || signature.len() != curve.size().saturating_mul(2) {
                    return Some(INVALID_PARAMETER);
                }
                let prehash = ecc::prehash(curve, hash)?;
                let point = self.blob().get(8..)?;
                Some(status(ecc::verify(curve, point, &prehash, signature)))
            }
        }
    }

    fn verify_rsa(&self, padding: Padding, flags: PadFlags, hash: &[u8], signature: &[u8]) -> Option<u32> {
        let (exponent, modulus) = public_parts(self.blob())?;
        let key = public_key(exponent, modulus)?;
        let size = key.size();
        // 長さが合っていて値が法以上の署名は、署名でなく引数の誤り。
        let out_of_range = || BigUint::from_bytes_be(signature) >= *key.n();
        let fits = |named: Hash| hash.len() == named.size();
        match (flags.0, padding) {
            (PAD_PKCS1, Padding::Pkcs1(named)) => {
                if !named.is_none_or(fits) || signature.len() < size {
                    return Some(INVALID_PARAMETER);
                }
                if signature.len() > size {
                    return Some(INVALID_SIGNATURE);
                }
                if out_of_range() {
                    return Some(INVALID_PARAMETER);
                }
                Some(status(key.verify(pkcs1(named, hash), hash, signature).is_ok()))
            }
            (PAD_PSS, Padding::Pss { hash: named, salt }) => {
                if signature.len() != size || out_of_range() {
                    return Some(INVALID_PARAMETER);
                }
                let holds = match named {
                    Hash::Md5 => return None,
                    Hash::Sha1 => key.verify(Pss::new_with_salt::<Sha1>(salt), hash, signature),
                    Hash::Sha256 => key.verify(Pss::new_with_salt::<Sha256>(salt), hash, signature),
                    Hash::Sha384 => key.verify(Pss::new_with_salt::<Sha384>(salt), hash, signature),
                    Hash::Sha512 => key.verify(Pss::new_with_salt::<Sha512>(salt), hash, signature),
                };
                Some(status(holds.is_ok()))
            }
            _ => Some(INVALID_PARAMETER),
        }
    }
}
