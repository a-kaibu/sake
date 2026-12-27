//! 署名、書き出し、鍵の生成の答え。

use rsa::Pss;
use rsa::traits::PublicKeyParts;
use sha1::Sha1;
use sha2::{Sha256, Sha384, Sha512};

use crate::blob::{CurveUse, Key};
use crate::entropy::Entropy;
use crate::verify::{PAD_PKCS1, PAD_PSS, PadFlags, pkcs1};
use crate::{Algorithm, BUFFER_TOO_SMALL, BlobType, Hash, INVALID_HANDLE, INVALID_PARAMETER, NOT_SUPPORTED, Padding, SUCCESS, ecc, rsa_key};

/// 出力先へ書く関数の答え。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// NTSTATUS。
    pub status: u32,
    /// 要る大きさの出力先へ書く値。書かなければ `None`。
    pub length: Option<usize>,
    /// 出力先へ書くバイト列。
    pub bytes: Option<Vec<u8>>,
}

impl Output {
    const fn refused(status: u32, length: Option<usize>) -> Self {
        Self { status, length, bytes: None }
    }

    /// 長さ `length` の結果を、`room` バイトの出力先 (NULL なら `None`) へ返す。出力先に書くときだけ `make` で作る。
    fn fill(length: usize, room: Option<usize>, make: impl FnOnce() -> Option<Vec<u8>>) -> Option<Self> {
        Some(match room {
            None => Self::refused(SUCCESS, Some(length)),
            Some(room) if room < length => Self::refused(BUFFER_TOO_SMALL, Some(length)),
            Some(_) => Self { status: SUCCESS, length: Some(length), bytes: Some(make()?) },
        })
    }
}

/// 生成を始めて、まだ仕上げていない鍵。
#[derive(Debug, Clone, Copy, PartialEq, Eq, sake_save::Save)]
pub struct Unfinished {
    /// アルゴリズム。
    #[save(1)]
    algorithm: Algorithm,
    /// 鍵のビット数。
    #[save(2)]
    bits: u32,
}

/// `BCryptGenerateKeyPair` に渡す値。
#[derive(Debug, Clone, Copy)]
pub struct Request {
    /// 鍵のビット数。
    pub bits: u32,
    /// 旗。
    pub flags: u32,
}

/// `BCryptGenerateKeyPair` の旗。
const BAD_GENERATE_FLAG: u32 = 1;

impl Unfinished {
    /// `BCryptGenerateKeyPair` の答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない旗と、8 の倍数でない RSA のビット数は `None`
    /// - 後: 仕上げていない鍵か、STATUS_INVALID_PARAMETER (旗が 1、RSA は 512 から 16384 の外、楕円曲線は 0 でも曲線のビット数でもない) @test(sake::guests bcryptsign::the_default_host_matches_windows)
    #[must_use]
    pub fn begin(algorithm: Algorithm, Request { bits, flags }: Request) -> Option<Result<Unfinished, u32>> {
        match flags {
            0 => {}
            BAD_GENERATE_FLAG => return Some(Err(INVALID_PARAMETER)),
            _ => return None,
        }
        let fits = match algorithm {
            Algorithm::Rsa => {
                if !(512..=16_384).contains(&bits) {
                    false
                } else if bits.checked_rem(8) == Some(0) {
                    true
                } else {
                    return None;
                }
            }
            Algorithm::Ecdsa { curve } | Algorithm::Ecdh { curve } => bits == 0 || bits == curve.bits(),
        };
        Some(if fits { Ok(Unfinished { algorithm, bits }) } else { Err(INVALID_PARAMETER) })
    }

    /// アルゴリズム。
    #[must_use]
    pub const fn algorithm(self) -> Algorithm {
        self.algorithm
    }

    /// 鍵のビット数 (楕円曲線は 0 なら曲線のビット数)。
    ///
    /// # 契約
    /// - 後: RSA は長さ、楕円曲線は曲線のビット数 @test(accepted_lengths_replace_the_bits_of_a_pending_key)
    #[must_use]
    pub const fn length(self) -> u32 {
        match self.algorithm {
            Algorithm::Rsa => self.bits,
            Algorithm::Ecdsa { curve } | Algorithm::Ecdh { curve } => curve.bits(),
        }
    }

    /// ビット数を `bits` にした鍵。
    ///
    /// # 契約
    /// - 後: [`Unfinished::length`] は RSA なら `bits` @test(accepted_lengths_replace_the_bits_of_a_pending_key)
    #[must_use]
    pub const fn with_bits(self, bits: u32) -> Unfinished {
        Unfinished { bits, ..self }
    }

    /// 仕上げていない鍵の `BCryptSignHash` の答え。RSA と鍵の合意はハンドルが、楕円曲線の署名は引数が誤り。
    #[must_use]
    pub const fn sign_refusal(self) -> u32 {
        match self.algorithm {
            Algorithm::Rsa | Algorithm::Ecdh { .. } => INVALID_HANDLE,
            Algorithm::Ecdsa { .. } => INVALID_PARAMETER,
        }
    }

    /// 仕上げていない鍵の `BCryptVerifySignature` と `BCryptExportKey` の答え。楕円曲線は測っていないので `None`。
    #[must_use]
    pub const fn use_refusal(self) -> Option<u32> {
        match self.algorithm {
            Algorithm::Rsa => Some(INVALID_HANDLE),
            Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } => None,
        }
    }

    /// 種 `seed` で鍵を作る。
    #[must_use]
    pub fn finish(self, seed: [u8; 32]) -> Option<Key> {
        let mut entropy = Entropy::new(seed);
        match self.algorithm {
            Algorithm::Rsa => rsa_key::generate(usize::try_from(self.bits).ok()?, &mut entropy),
            Algorithm::Ecdsa { curve } => ecc::generate(CurveUse::Signing, curve, &mut entropy),
            Algorithm::Ecdh { curve } => ecc::generate(CurveUse::Agreement, curve, &mut entropy),
        }
    }
}

impl Key {
    /// 種 `seed` で `bits` ビットの RSA の鍵を作る (CryptoAPI の鍵は BCrypt より短い長さも持つ)。
    ///
    /// # 契約
    /// - 後: 同じ長さと種は同じ鍵。素数を選べない長さは `None` @test(a_made_key_signs_what_it_verifies)
    #[must_use]
    pub fn generate_rsa(bits: u32, seed: [u8; 32]) -> Option<Key> {
        rsa_key::generate(usize::try_from(bits).ok()?, &mut Entropy::new(seed))
    }

    /// `BCryptExportKey` の答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない組 (公開鍵だけの鍵の PRIVATEBLOB と RSAFULLPRIVATEBLOB など) は `None`
    /// - 後: 持つ部分の並びを [`Output::fill`] で返す。公開鍵だけの鍵の秘密の並びは STATUS_INVALID_PARAMETER、合わない種類は STATUS_NOT_SUPPORTED @test(sake::guests bcryptsign::the_default_host_matches_windows)
    #[must_use]
    pub fn export(&self, kind: BlobType, room: Option<usize>) -> Option<Output> {
        let public = self.public.blob();
        let give = |blob: &[u8]| Output::fill(blob.len(), room, || Some(blob.to_vec()));
        match (self.public.algorithm(), kind, &self.secret) {
            (Algorithm::Rsa, BlobType::RsaPublic | BlobType::Public, _) | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::EccPublic | BlobType::Public, _) => give(public),
            (Algorithm::Rsa, BlobType::RsaPrivate | BlobType::Private, Some(secret)) | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::EccPrivate | BlobType::Private, Some(secret)) => give(secret),
            (Algorithm::Rsa, BlobType::RsaFull, Some(secret)) => give(&rsa_key::full_blob(secret)?),
            (Algorithm::Rsa, BlobType::RsaPrivate, None) => Some(Output::refused(INVALID_PARAMETER, None)),
            // 公開鍵の大きさを書いて断る。
            (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::EccPrivate, None) => Some(Output::refused(INVALID_PARAMETER, Some(public.len()))),
            (Algorithm::Rsa, BlobType::EccPublic | BlobType::Other, _) | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::RsaPublic | BlobType::Other, _) => Some(Output::refused(NOT_SUPPORTED, None)),
            (Algorithm::Rsa, BlobType::RsaFull | BlobType::Private, None)
            | (Algorithm::Rsa, BlobType::EccPrivate, _)
            | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::Private, None)
            | (Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. }, BlobType::RsaPrivate | BlobType::RsaFull, _) => None,
        }
    }

    /// `BCryptSignHash` の答え。楕円曲線と塩のある PSS の乱数は `seed` から作る。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方 (空のハッシュ、ハッシュと長さの違う PSS、MD5 の PSS、楕円曲線の 0 と 2 の他の旗) は `None`
    /// - 後: 署名を [`Output::fill`] で返す。秘密の部分が無いか、旗・詰め方・長さの誤りは STATUS_INVALID_PARAMETER (RSA は法の大きさを書いてから断る) @test(sake::guests bcryptsign::the_default_host_matches_windows) @test(a_made_key_signs_what_it_verifies)
    #[must_use]
    pub fn sign(&self, padding: Padding, flags: PadFlags, hash: &[u8], room: Option<usize>, seed: [u8; 32]) -> Option<Output> {
        if hash.is_empty() {
            return None;
        }
        let mut entropy = Entropy::new(seed);
        match self.public.algorithm() {
            Algorithm::Rsa => {
                let (exponent, modulus) = rsa_key::public_parts(self.public.blob())?;
                let size = rsa_key::public_key(exponent, modulus)?.size();
                let wrong = Some(Output::refused(INVALID_PARAMETER, Some(size)));
                let Some(secret) = &self.secret else { return wrong };
                match (flags.0, padding) {
                    (PAD_PKCS1, Padding::Pkcs1(named)) => {
                        if named.is_some_and(|named| hash.len() != named.size()) {
                            return wrong;
                        }
                        let scheme = pkcs1(named, hash);
                        Output::fill(size, room, || rsa_key::private_key(secret)?.sign(scheme, hash).ok())
                    }
                    (PAD_PSS, Padding::Pss { hash: named, salt }) => {
                        if hash.len() != named.size() {
                            return None;
                        }
                        // 塩は、法の大きさからハッシュと 2 バイトを引いた長さまで。
                        if size.checked_sub(named.size()).and_then(|rest| rest.checked_sub(2)).is_none_or(|most| salt > most) {
                            return wrong;
                        }
                        Output::fill(size, room, || {
                            let key = rsa_key::private_key(secret)?;
                            match named {
                                Hash::Md5 => None,
                                Hash::Sha1 => key.sign_with_rng(&mut entropy, Pss::new_with_salt::<Sha1>(salt), hash).ok(),
                                Hash::Sha256 => key.sign_with_rng(&mut entropy, Pss::new_with_salt::<Sha256>(salt), hash).ok(),
                                Hash::Sha384 => key.sign_with_rng(&mut entropy, Pss::new_with_salt::<Sha384>(salt), hash).ok(),
                                Hash::Sha512 => key.sign_with_rng(&mut entropy, Pss::new_with_salt::<Sha512>(salt), hash).ok(),
                            }
                        })
                    }
                    _ => wrong,
                }
            }
            Algorithm::Ecdsa { curve } | Algorithm::Ecdh { curve } => {
                let kind = match self.public.algorithm() {
                    Algorithm::Ecdh { .. } => CurveUse::Agreement,
                    Algorithm::Ecdsa { .. } | Algorithm::Rsa => CurveUse::Signing,
                };
                let wrong = Some(Output::refused(INVALID_PARAMETER, None));
                let Some(secret) = &self.secret else { return wrong };
                match (flags.0, padding) {
                    (0 | PAD_PKCS1, Padding::None) => {
                        let prehash = ecc::prehash(curve, hash)?;
                        Output::fill(curve.size().saturating_mul(2), room, || ecc::sign(kind, curve, secret, &prehash, &mut entropy))
                    }
                    (0, _) => wrong,
                    _ => None,
                }
            }
        }
    }
}
