//! 暗号のサービスの RSA の公開鍵: `CryptImportKey`・`CryptExportKey` の PUBLICKEYBLOB、`CryptGetKeyParam`、
//! `CryptVerifySignature`。
//!
//! 全て Windows 実機 (guest/cryptrsa.golden) で、PROV_RSA_FULL の CRYPT_VERIFYCONTEXT の提供者で測った。
//! - 並びは BLOBHEADER (種類 6、版 2、予約、ALG_ID)、"RSA1"、ビット数、指数、法 (リトルエンディアン、ビット数の分)。後ろの
//!   余りは読まない。予約は読まず、書き出すときは 0。
//! - 署名はリトルエンディアンで、旗 0 は DigestInfo の付いた署名と付かない署名のどちらも受ける。CRYPT_NOHASHOID (1) は付かない
//!   署名だけを受ける。長さが法と違う署名は NTE_BAD_SIGNATURE、長さが合って値が法以上の署名は ERROR_INVALID_PARAMETER。

use sake_cng_core::{Hash, Pkcs1Signature, word};
use sake_save::Save;

use crate::private_key::BITS;
use crate::key::{KP_ALGID, KP_BLOCKLEN, KP_KEYLEN, KP_PERMISSIONS, KP_SALT, PERMISSIONS, Param, Refused};

#[cfg(test)]
mod tests;

/// PUBLICKEYBLOB。
pub const PUBLIC_BLOB: u32 = 6;
/// PRIVATEKEYBLOB (公開鍵は書き出せない)。
const PRIVATE_BLOB: u32 = 7;
/// 測った、どの並びの種類でもない番号。
const UNKNOWN_BLOB: u32 = 99;
/// BLOBHEADER の版。
const VERSION: u8 = 2;
/// CALG_RSA_SIGN と CALG_RSA_KEYX。
const ALGORITHMS: [u32; 2] = [0x2400, 0xA400];
/// "RSA1"。
const MAGIC: u32 = 0x3141_5352;
/// 並びの法の前の大きさ。
const HEADER: usize = 20;
/// CRYPT_EXPORTABLE (公開鍵では何も変えない)。
const EXPORTABLE: u32 = 1;
/// 読み込みと書き出しで断ると測った旗。
const REFUSED_FLAG: u32 = 0x1234;
/// CRYPT_NOHASHOID。
const NO_HASH_OID: u32 = 1;

/// 読み込んだ RSA の公開鍵。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct RsaPublic {
    /// ALG_ID。
    pub(crate) algorithm: u32,
    /// 法のビット数。
    pub(crate) bits: u32,
    /// 公開の指数。
    pub(crate) exponent: u32,
    /// 法 (リトルエンディアン)。
    pub(crate) modulus: Vec<u8>,
}

/// `CryptImportKey` の旗の確かめ。
///
/// # 契約
/// - 拒む: 0x1234 は [`Refused::Flags`]、0 と CRYPT_EXPORTABLE でない他の旗は測っていない
/// - 後: 0 と CRYPT_EXPORTABLE は通る @test(refusals_follow_the_blob)
pub const fn import_flags(flags: u32) -> Result<(), Refused> {
    match flags {
        0 | EXPORTABLE => Ok(()),
        REFUSED_FLAG => Err(Refused::Flags),
        _ => Err(Refused::Unmeasured),
    }
}

/// `CryptExportKey` の並びの種類と旗の確かめ。
///
/// # 契約
/// - 拒む: 旗 0x1234 は [`Refused::Flags`]、PRIVATEKEYBLOB と 99 は [`Refused::KeyState`]、他は測っていない
/// - 後: 旗 0 の PUBLICKEYBLOB は通る @test(refusals_follow_the_blob)
pub const fn export_request(Export { kind, flags }: Export) -> Result<(), Refused> {
    match (kind, flags) {
        (_, REFUSED_FLAG) => Err(Refused::Flags),
        (PUBLIC_BLOB, 0) => Ok(()),
        (PRIVATE_BLOB | UNKNOWN_BLOB, 0) => Err(Refused::KeyState),
        _ => Err(Refused::Unmeasured),
    }
}

/// x64 の Windows が、公開鍵の取り出しを鍵の状態で断るときに受け取り先の頭へ残すバイト (32bit は何も書かない、guest/x64cryptrsa.golden)。
///
/// # 契約
/// - 後: 旗 0 の PRIVATEKEYBLOB と 99 は、求められた種類と版 2 と予約の 0。他は `None` @test(wide_leftovers_follow_the_request)
#[must_use]
pub const fn wide_refused_header(Export { kind, flags }: Export) -> Option<[u8; 4]> {
    match (kind, flags) {
        (PRIVATE_BLOB | UNKNOWN_BLOB, 0) => Some([kind.to_le_bytes()[0], VERSION, 0, 0]),
        _ => None,
    }
}

/// x64 の Windows が、並び `blob` より短い `room` バイトの受け取り先の頭へ残すバイト (32bit は何も書かない)。
///
/// # 契約
/// - 後: 受け取り先が 8 バイト以上なら並びの頭の 8 バイト (BLOBHEADER)。より短い受け取り先は測っていないので `None` @test(wide_leftovers_follow_the_request)
#[must_use]
pub fn wide_short_header(blob: &[u8], room: u32) -> Option<[u8; 8]> {
    blob.first_chunk().copied().filter(|header: &[u8; 8]| u32::try_from(header.len()).is_ok_and(|len| len <= room))
}

/// `CryptExportKey` の並びの種類と旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Export {
    /// 並びの種類。
    pub kind: u32,
    /// 旗。
    pub flags: u32,
}

impl RsaPublic {
    /// PUBLICKEYBLOB `blob` の鍵。
    ///
    /// # 契約
    /// - 拒む: 短い並びと合わないビット数は [`Refused::Length`]、版は [`Refused::Version`]、種類 99 は [`Refused::Type`]、
    ///   ALG_ID は [`Refused::Data`]、他の種類・印・ビット数は測っていない
    /// - 後: 並びの鍵 @test(refusals_follow_the_blob)
    pub fn import(blob: &[u8]) -> Result<RsaPublic, Refused> {
        let Some((header, _)) = blob.split_first_chunk::<HEADER>() else {
            return Err(Refused::Length);
        };
        let [kind, version, ..] = *header;
        if u32::from(kind) != PUBLIC_BLOB {
            return Err(if u32::from(kind) == UNKNOWN_BLOB { Refused::Type } else { Refused::Unmeasured });
        }
        if version != VERSION {
            return Err(Refused::Version);
        }
        let (Some(algorithm), Some(magic), Some(bits), Some(exponent)) = (word(blob, 4), word(blob, 8), word(blob, 12), word(blob, 16)) else {
            return Err(Refused::Length);
        };
        if !ALGORITHMS.contains(&algorithm) {
            return Err(Refused::Data);
        }
        if magic != MAGIC {
            return Err(Refused::Unmeasured);
        }
        let Ok(length) = usize::try_from(bits / 8) else {
            return Err(Refused::Length);
        };
        let Some(modulus) = blob.get(HEADER..).and_then(|rest| rest.get(..length)).filter(|_| bits != 0) else {
            return Err(Refused::Length);
        };
        if !BITS.contains(&bits) || bits % 8 != 0 {
            return Err(Refused::Unmeasured);
        }
        Ok(RsaPublic { algorithm, bits, exponent, modulus: modulus.to_vec() })
    }

    /// PUBLICKEYBLOB。
    ///
    /// # 契約
    /// - 後: 予約を 0 にした、読み込んだ鍵の並び @test(refusals_follow_the_blob)
    #[must_use]
    pub fn blob(&self) -> Vec<u8> {
        let mut blob = vec![6, VERSION, 0, 0];
        for word in [self.algorithm, MAGIC, self.bits, self.exponent] {
            blob.extend_from_slice(&word.to_le_bytes());
        }
        blob.extend_from_slice(&self.modulus);
        blob
    }

    /// 項目 `which` の値。
    ///
    /// # 契約
    /// - 後: ALG_ID・塊の長さと鍵の長さ (ビット)・許可。塩は無い @test(refusals_follow_the_blob)
    #[must_use]
    pub fn param(&self, which: u32) -> Param {
        let number = |value: u32| Param::Value(value.to_le_bytes().to_vec());
        match which {
            KP_ALGID => number(self.algorithm),
            KP_BLOCKLEN | KP_KEYLEN => number(self.bits),
            KP_PERMISSIONS => number(PERMISSIONS),
            KP_SALT => Param::NotFound,
            _ => Param::Unmeasured,
        }
    }

    /// ハッシュの値 `digest` の署名 `signature` (リトルエンディアン) が合うか。
    ///
    /// # 契約
    /// - 拒む: 旗 0x1234 は [`Refused::Flags`]、法以上の値の署名は [`Refused::Range`]、0 と CRYPT_NOHASHOID でない旗は測っていない
    /// - 後: 冒頭の「署名」の条件。長さが法と違えば合わない @test(sake::guests cryptrsa::the_default_host_matches_windows)
    pub fn verify(&self, Signed { named, digest, signature, flags }: Signed<'_>) -> Result<bool, Refused> {
        let named = match flags {
            0 => Some(named),
            NO_HASH_OID => None,
            REFUSED_FLAG => return Err(Refused::Flags),
            _ => return Err(Refused::Unmeasured),
        };
        if signature.len() != self.modulus.len() {
            return Ok(false);
        }
        let modulus: Vec<u8> = self.modulus.iter().rev().copied().collect();
        let signature: Vec<u8> = signature.iter().rev().copied().collect();
        // どちらも同じ長さのビッグエンディアンなので、バイト列の大小が値の大小。
        if signature >= modulus {
            return Err(Refused::Range);
        }
        let holds = |named| Pkcs1Signature { exponent: self.exponent, modulus: &modulus, named, digest, signature: &signature }.holds();
        Ok(match named {
            Some(named) => holds(Some(named)) || holds(None),
            None => holds(None),
        })
    }
}

/// 確かめる署名。
#[derive(Clone, Copy, Debug)]
pub struct Signed<'a> {
    /// ハッシュの種類。
    pub named: Hash,
    /// ハッシュの値。
    pub digest: &'a [u8],
    /// 署名 (リトルエンディアン)。
    pub signature: &'a [u8],
    /// 旗。
    pub flags: u32,
}
