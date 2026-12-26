//! 公開鍵の並びの読み書き。並びは見出しの語 (リトルエンディアン) と、ビッグエンディアンの数。

use sake_save::Save;

use crate::{Algorithm, BAD_DATA, Curve, INVALID_PARAMETER, NOT_SUPPORTED};

/// BCRYPT_RSAPUBLIC_MAGIC ("RSA1")。
const RSA_MAGIC: u32 = 0x3141_5352;
/// BCRYPT_RSAKEY_BLOB の見出しのバイト数。
const RSA_HEADER: usize = 24;
/// BCRYPT_ECCKEY_BLOB の見出しのバイト数。
const ECC_HEADER: usize = 8;

/// BCRYPT_ECDSA_PUBLIC_*_MAGIC ("ECS1"・"ECS3"・"ECS5")。
const fn ecdsa_magic(curve: Curve) -> u32 {
    match curve {
        Curve::P256 => 0x3153_4345,
        Curve::P384 => 0x3353_4345,
        Curve::P521 => 0x3553_4345,
    }
}

/// 鍵の並びの種類の名前。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlobType {
    /// "RSAPUBLICBLOB"。
    RsaPublic,
    /// "ECCPUBLICBLOB"。
    EccPublic,
    /// "PUBLICBLOB" (どのアルゴリズムの公開鍵も)。
    Public,
    /// "RSAPRIVATEBLOB"。
    RsaPrivate,
    /// 他の名前。
    Other,
}

/// `name` の種類。
#[must_use]
pub fn blob_type(name: &[u16]) -> BlobType {
    let is = |text: &str| name.iter().copied().eq(text.encode_utf16());
    if is("RSAPUBLICBLOB") {
        BlobType::RsaPublic
    } else if is("ECCPUBLICBLOB") {
        BlobType::EccPublic
    } else if is("PUBLICBLOB") {
        BlobType::Public
    } else if is("RSAPRIVATEBLOB") {
        BlobType::RsaPrivate
    } else {
        BlobType::Other
    }
}

/// 読み込んだ公開鍵。並びは書き出すときの形で持つ。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct PublicKey {
    /// アルゴリズム。
    #[save(1)]
    algorithm: Algorithm,
    /// 公開鍵の並び。
    #[save(2)]
    blob: Vec<u8>,
}

/// 並びの `at` バイト目の語。
fn word(blob: &[u8], at: usize) -> Option<u32> {
    let bytes = blob.get(at..)?.first_chunk::<4>()?;
    Some(u32::from_le_bytes(*bytes))
}

/// RSA の並びの (指数, 法)。
pub(crate) fn rsa_parts(blob: &[u8]) -> Option<(&[u8], &[u8])> {
    let length = |at| usize::try_from(word(blob, at)?).ok();
    let (exponent, modulus) = (length(8)?, length(12)?);
    let (exponent, modulus) = blob.get(RSA_HEADER..)?.split_at_checked(exponent).map(|(e, rest)| (e, (rest, modulus)))?;
    let (rest, length) = modulus;
    (rest.len() == length).then_some((exponent, rest))
}

impl PublicKey {
    /// アルゴリズム `algorithm` の提供者で、種類 `kind` の並び `blob` を読む。
    ///
    /// # 契約
    /// - 拒む: 秘密鍵の並びの読み込みは測っていないので `None`
    /// - 後: 鍵か、Windows と同じ NTSTATUS (種類がアルゴリズムと違えば STATUS_NOT_SUPPORTED、RSA の形違いは NTE_BAD_DATA、楕円曲線の形違いと曲線に無い点は STATUS_INVALID_PARAMETER) @test(sake::guests bcryptkey::the_default_host_matches_windows) @test(any_blob_is_answered)
    #[must_use]
    pub fn import(algorithm: Algorithm, kind: BlobType, blob: &[u8]) -> Option<Result<PublicKey, u32>> {
        let fits = matches!(
            (algorithm, kind),
            (Algorithm::Rsa, BlobType::RsaPublic | BlobType::Public | BlobType::RsaPrivate) | (Algorithm::Ecdsa { .. }, BlobType::EccPublic | BlobType::Public)
        );
        if !fits {
            return Some(Err(NOT_SUPPORTED));
        }
        let kept = match algorithm {
            Algorithm::Rsa => {
                let magic = word(blob, 0);
                if kind == BlobType::RsaPrivate {
                    // 公開鍵の印の並びは秘密鍵として読めない。秘密鍵の印の並びは測っていない。
                    return (magic == Some(RSA_MAGIC)).then_some(Err(BAD_DATA));
                }
                let whole = magic == Some(RSA_MAGIC) && rsa_parts(blob).is_some_and(|(exponent, modulus)| crate::verify::rsa_key(exponent, modulus).is_some());
                if !whole {
                    return Some(Err(BAD_DATA));
                }
                blob.to_vec()
            }
            Algorithm::Ecdsa { curve } => {
                let size = curve.size();
                let end = ECC_HEADER.saturating_add(size.saturating_mul(2));
                let shaped = word(blob, 0) == Some(ecdsa_magic(curve)) && word(blob, 4).map(usize::try_from) == Some(Ok(size));
                // 後ろの余りは読まない。
                let Some(kept) = blob.get(..end).filter(|_| shaped) else { return Some(Err(INVALID_PARAMETER)) };
                if !kept.get(ECC_HEADER..).is_some_and(|point| crate::verify::on_curve(curve, point)) {
                    return Some(Err(INVALID_PARAMETER));
                }
                kept.to_vec()
            }
        };
        Some(Ok(PublicKey { algorithm, blob: kept }))
    }

    /// アルゴリズム。
    #[must_use]
    pub const fn algorithm(&self) -> Algorithm {
        self.algorithm
    }

    /// 書き出す並び。
    pub(crate) fn blob(&self) -> &[u8] {
        &self.blob
    }

    /// 種類 `kind` で書き出す並び。
    ///
    /// # 契約
    /// - 拒む: 秘密の並びの楕円曲線の鍵の書き出しは測っていないので `None`
    /// - 後: 公開の種類なら読んだ並び。RSA の秘密の並びは STATUS_INVALID_PARAMETER、他の種類は STATUS_NOT_SUPPORTED @test(sake::guests bcryptkey::the_default_host_matches_windows)
    #[must_use]
    pub fn export(&self, kind: BlobType) -> Option<Result<&[u8], u32>> {
        match (self.algorithm, kind) {
            (Algorithm::Rsa, BlobType::RsaPublic | BlobType::Public) | (Algorithm::Ecdsa { .. }, BlobType::EccPublic | BlobType::Public) => Some(Ok(&self.blob)),
            (Algorithm::Rsa, BlobType::RsaPrivate) => Some(Err(INVALID_PARAMETER)),
            (Algorithm::Ecdsa { .. }, BlobType::RsaPrivate) => None,
            (Algorithm::Rsa | Algorithm::Ecdsa { .. }, BlobType::RsaPublic | BlobType::EccPublic | BlobType::Other) => Some(Err(NOT_SUPPORTED)),
        }
    }
}
