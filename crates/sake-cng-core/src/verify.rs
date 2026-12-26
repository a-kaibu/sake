//! 署名の確かめ。

use p256::ecdsa::signature::hazmat::PrehashVerifier;
use rsa::pkcs1v15::Pkcs1v15Sign;
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, Pss, RsaPublicKey};
use sha1::Sha1;
use sha2::{Sha256, Sha384, Sha512};

use crate::blob::{PublicKey, rsa_parts};
use crate::{Algorithm, Curve, INVALID_PARAMETER, INVALID_SIGNATURE, SUCCESS};

/// RSA の法のビット数の上限 (BCRYPT の RSA の鍵の上限)。
const MODULUS_BITS: usize = 16_384;

/// BCRYPT_PAD_PKCS1。
const PAD_PKCS1: u32 = 2;
/// BCRYPT_PAD_PSS。
const PAD_PSS: u32 = 8;

/// 署名の下のハッシュ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hash {
    /// "MD5"。
    Md5,
    /// "SHA1"。
    Sha1,
    /// "SHA256"。
    Sha256,
    /// "SHA384"。
    Sha384,
    /// "SHA512"。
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
    const fn size(self) -> usize {
        match self {
            Hash::Md5 => 16,
            Hash::Sha1 => 20,
            Hash::Sha256 => 32,
            Hash::Sha384 => 48,
            Hash::Sha512 => 64,
        }
    }

    /// PKCS#1 v1.5 の DigestInfo の、ハッシュの前の並び (RFC 8017 9.2)。
    const fn digest_info(self) -> &'static [u8] {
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

/// (指数, 法) の RSA の公開鍵。
pub(crate) fn rsa_key(exponent: &[u8], modulus: &[u8]) -> Option<RsaPublicKey> {
    RsaPublicKey::new_with_max_size(BigUint::from_bytes_be(modulus), BigUint::from_bytes_be(exponent), MODULUS_BITS).ok()
}

/// 座標の並び `point` (x と y) の SEC1 の形。
fn sec1(point: &[u8]) -> Vec<u8> {
    let mut whole = vec![4];
    whole.extend_from_slice(point);
    whole
}

/// 座標の並び `point` が曲線の上の点。
pub(crate) fn on_curve(curve: Curve, point: &[u8]) -> bool {
    let point = sec1(point);
    match curve {
        Curve::P256 => p256::ecdsa::VerifyingKey::from_sec1_bytes(&point).is_ok(),
        Curve::P384 => p384::ecdsa::VerifyingKey::from_sec1_bytes(&point).is_ok(),
        Curve::P521 => p521::ecdsa::VerifyingKey::from_sec1_bytes(&point).is_ok(),
    }
}

/// 曲線の鍵 `point` で、座標の長さに揃えたハッシュ `prehash` の署名 `signature` (r と s) を確かめる。
fn ecdsa(curve: Curve, point: &[u8], prehash: &[u8], signature: &[u8]) -> bool {
    let point = sec1(point);
    match curve {
        Curve::P256 => p256::ecdsa::VerifyingKey::from_sec1_bytes(&point).ok().zip(p256::ecdsa::Signature::from_slice(signature).ok()).is_some_and(|(key, signature)| key.verify_prehash(prehash, &signature).is_ok()),
        Curve::P384 => p384::ecdsa::VerifyingKey::from_sec1_bytes(&point).ok().zip(p384::ecdsa::Signature::from_slice(signature).ok()).is_some_and(|(key, signature)| key.verify_prehash(prehash, &signature).is_ok()),
        Curve::P521 => p521::ecdsa::VerifyingKey::from_sec1_bytes(&point).ok().zip(p521::ecdsa::Signature::from_slice(signature).ok()).is_some_and(|(key, signature)| key.verify_prehash(prehash, &signature).is_ok()),
    }
}

const fn status(holds: bool) -> u32 {
    if holds { SUCCESS } else { INVALID_SIGNATURE }
}

impl PublicKey {
    /// `BCryptVerifySignature` の答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方 (空のハッシュ、P-521 の 66 バイトを超えるハッシュ、MD5 の PSS) は `None`
    /// - 後: 署名が合えば STATUS_SUCCESS、合わなければ STATUS_INVALID_SIGNATURE、旗・詰め方・長さの誤りは STATUS_INVALID_PARAMETER @test(sake::guests bcryptkey::the_default_host_matches_windows) @test(a_changed_signature_does_not_verify)
    #[must_use]
    pub fn verify(&self, padding: Padding, flags: u32, hash: &[u8], signature: &[u8]) -> Option<u32> {
        if hash.is_empty() {
            return None;
        }
        match self.algorithm() {
            Algorithm::Rsa => self.verify_rsa(padding, flags, hash, signature),
            Algorithm::Ecdsa { curve } => {
                let size = curve.size();
                if flags != 0 || padding != Padding::None || signature.len() != size.saturating_mul(2) {
                    return Some(INVALID_PARAMETER);
                }
                if curve == Curve::P521 && hash.len() > size {
                    return None;
                }
                // 曲線の位数の長さを超える分は捨て、足りなければ上を 0 で埋める。
                let mut prehash = vec![0; size.saturating_sub(hash.len())];
                prehash.extend(hash.iter().take(size));
                let point = self.blob().get(8..)?;
                Some(status(ecdsa(curve, point, &prehash, signature)))
            }
        }
    }

    fn verify_rsa(&self, padding: Padding, flags: u32, hash: &[u8], signature: &[u8]) -> Option<u32> {
        let (exponent, modulus) = rsa_parts(self.blob())?;
        let key = rsa_key(exponent, modulus)?;
        let size = key.size();
        let fits = |named: Hash| hash.len() == named.size();
        match (flags, padding) {
            (PAD_PKCS1, Padding::Pkcs1(named)) => {
                if !named.is_none_or(fits) || signature.len() < size {
                    return Some(INVALID_PARAMETER);
                }
                if signature.len() > size {
                    return Some(INVALID_SIGNATURE);
                }
                // 名前が NULL の PKCS1 は、DigestInfo を付けずにハッシュをそのまま比べる。
                let prefix: &[u8] = match named {
                    Some(named) => named.digest_info(),
                    None => &[],
                };
                let scheme = Pkcs1v15Sign { hash_len: Some(hash.len()), prefix: prefix.into() };
                Some(status(key.verify(scheme, hash, signature).is_ok()))
            }
            (PAD_PSS, Padding::Pss { hash: named, salt }) => {
                if signature.len() != size {
                    return None;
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
