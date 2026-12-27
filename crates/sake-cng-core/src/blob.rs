//! 鍵の並びの読み書き。並びは見出しの語 (リトルエンディアン) と、ビッグエンディアンの数。

use sake_save::Save;

use sake_num::{Absent, OrAbsent};

use crate::{Algorithm, BAD_DATA, Curve, INVALID_PARAMETER, NOT_SUPPORTED, ecc, rsa_key};

/// BCRYPT_RSAPUBLIC_MAGIC ("RSA1")。
pub(crate) const RSA_PUBLIC_MAGIC: u32 = 0x3141_5352;
/// BCRYPT_RSAPRIVATE_MAGIC ("RSA2")。
pub(crate) const RSA_PRIVATE_MAGIC: u32 = 0x3241_5352;
/// BCRYPT_RSAFULLPRIVATE_MAGIC ("RSA3")。
pub(crate) const RSA_FULL_MAGIC: u32 = 0x3341_5352;
/// BCRYPT_RSAKEY_BLOB の見出しのバイト数。
pub(crate) const RSA_HEADER: usize = 24;
/// BCRYPT_ECCKEY_BLOB の見出しのバイト数。
pub(crate) const ECC_HEADER: usize = 8;

/// 楕円曲線の鍵の使い方。並びの印が違う。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CurveUse {
    /// 署名 (ECDSA)。
    Signing,
    /// 鍵の合意 (ECDH)。
    Agreement,
}

impl CurveUse {
    /// 曲線 `curve` のこの使い方のアルゴリズム。
    pub(crate) const fn algorithm(self, curve: Curve) -> Algorithm {
        match self {
            CurveUse::Signing => Algorithm::Ecdsa { curve },
            CurveUse::Agreement => Algorithm::Ecdh { curve },
        }
    }

    /// BCRYPT_*_PUBLIC_*_MAGIC ("ECS1"・"ECK1" など)。
    pub(crate) const fn public_magic(self, curve: Curve) -> u32 {
        match (self, curve) {
            (CurveUse::Signing, Curve::P256) => 0x3153_4345,
            (CurveUse::Signing, Curve::P384) => 0x3353_4345,
            (CurveUse::Signing, Curve::P521) => 0x3553_4345,
            (CurveUse::Agreement, Curve::P256) => 0x314B_4345,
            (CurveUse::Agreement, Curve::P384) => 0x334B_4345,
            (CurveUse::Agreement, Curve::P521) => 0x354B_4345,
        }
    }

    /// BCRYPT_*_PRIVATE_*_MAGIC ("ECS2"・"ECK2" など)。公開の見出しの末尾の字の次の字で終わる。
    pub(crate) const fn private_magic(self, curve: Curve) -> u32 {
        self.public_magic(curve).wrapping_add(0x0100_0000)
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
    /// "RSAFULLPRIVATEBLOB"。
    RsaFull,
    /// "ECCPRIVATEBLOB"。
    EccPrivate,
    /// "PRIVATEBLOB" (どのアルゴリズムの秘密鍵も)。
    Private,
    /// 他の名前。
    Other,
}

/// `name` の種類。
#[must_use]
pub fn blob_type(name: &[u16]) -> BlobType {
    [
        ("RSAPUBLICBLOB", BlobType::RsaPublic),
        ("ECCPUBLICBLOB", BlobType::EccPublic),
        ("PUBLICBLOB", BlobType::Public),
        ("RSAPRIVATEBLOB", BlobType::RsaPrivate),
        ("RSAFULLPRIVATEBLOB", BlobType::RsaFull),
        ("ECCPRIVATEBLOB", BlobType::EccPrivate),
        ("PRIVATEBLOB", BlobType::Private),
    ]
    .into_iter()
    .find(|(text, _)| name.iter().copied().eq(text.encode_utf16()))
    .map(|(_, kind)| kind)
    .absent(Absent::NotFound, BlobType::Other)
}

/// 鍵の公開の部分。並びは書き出すときの形で持つ。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct PublicKey {
    /// アルゴリズム。
    #[save(1)]
    algorithm: Algorithm,
    /// 公開鍵の並び。
    #[save(2)]
    blob: Vec<u8>,
}

/// 読み込んだか作った鍵。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Key {
    /// 公開の部分。
    #[save(1)]
    pub(crate) public: PublicKey,
    /// 秘密鍵の並び (RSA は BCRYPT_RSAKEY_BLOB の RSA2 の形、楕円曲線は秘密の BCRYPT_ECCKEY_BLOB)。
    #[save(2)]
    pub(crate) secret: Option<Vec<u8>>,
}

/// 並びの `at` バイト目の語。
///
/// # 契約
/// - 拒む: 4 バイトに届かなければ `None`
/// - 後: そこからの 4 バイトのリトルエンディアンの語 @test(any_blob_is_answered)
#[must_use]
pub fn word(blob: &[u8], at: usize) -> Option<u32> {
    let bytes = blob.get(at..)?.first_chunk::<4>()?;
    Some(u32::from_le_bytes(*bytes))
}

impl PublicKey {
    pub(crate) const fn new(algorithm: Algorithm, blob: Vec<u8>) -> Self {
        Self { algorithm, blob }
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
}

/// 読み込みの答え: 鍵か NTSTATUS。`None` は測っていない使い方。
pub type Imported = Option<Result<Key, u32>>;

impl Key {
    /// 公開の部分。
    #[must_use]
    pub const fn public(&self) -> &PublicKey {
        &self.public
    }

    /// アルゴリズム `algorithm` の提供者で、種類 `kind` の並び `blob` を読む。
    ///
    /// # 契約
    /// - 拒む: 測っていない種類の組と並び (合わない CRT の値、点と合わない秘密の数など) は `None`
    /// - 後: 鍵か、Windows と同じ NTSTATUS (種類がアルゴリズムと違えば STATUS_NOT_SUPPORTED、RSA の形違いは NTE_BAD_DATA、楕円曲線の形違いと曲線に無い点は STATUS_INVALID_PARAMETER) @test(sake::guests bcryptsign::the_default_host_matches_windows) @test(any_blob_is_answered)
    #[must_use]
    pub fn import(algorithm: Algorithm, kind: BlobType, blob: &[u8]) -> Imported {
        match (algorithm, kind) {
            (Algorithm::Rsa, BlobType::RsaPublic | BlobType::Public) => Some(rsa_key::import_public(blob).ok_or(BAD_DATA)),
            (Algorithm::Rsa, BlobType::RsaPrivate | BlobType::Private) => rsa_key::import_private(blob),
            (Algorithm::Rsa, BlobType::RsaFull) => rsa_key::import_full(blob),
            (Algorithm::Ecdsa { curve }, BlobType::EccPublic | BlobType::Public) => Some(ecc::import_public(CurveUse::Signing, curve, blob).ok_or(INVALID_PARAMETER)),
            (Algorithm::Ecdsa { curve }, BlobType::EccPrivate | BlobType::Private) => ecc::import_private(CurveUse::Signing, curve, blob),
            (Algorithm::Ecdh { curve }, BlobType::EccPublic | BlobType::Public) => Some(ecc::import_public(CurveUse::Agreement, curve, blob).ok_or(INVALID_PARAMETER)),
            (Algorithm::Ecdh { curve }, BlobType::EccPrivate | BlobType::Private) => ecc::import_private(CurveUse::Agreement, curve, blob),
            (Algorithm::Rsa, BlobType::EccPrivate) | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::RsaPrivate | BlobType::RsaFull) => None,
            (Algorithm::Rsa, BlobType::EccPublic | BlobType::Other) | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::RsaPublic | BlobType::Other) => Some(Err(NOT_SUPPORTED)),
        }
    }
}
