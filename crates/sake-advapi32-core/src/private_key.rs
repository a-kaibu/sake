//! 暗号のサービスの RSA の鍵の組: `CryptGenKey`・`CryptGetUserKey`・`CryptSignHash` と PRIVATEKEYBLOB。
//!
//! 全て Windows 実機 (guest/cryptgen.golden) で、PROV_RSA_FULL の CRYPT_VERIFYCONTEXT の提供者で測った。
//! - 鍵の長さは旗の上位 16 ビット (0 は 1024) で、384 から 16384 の 8 の倍数だけが通る。
//! - AT_KEYEXCHANGE と CALG_RSA_KEYX は鍵交換の鍵、AT_SIGNATURE と CALG_RSA_SIGN は署名の鍵。
//! - PRIVATEKEYBLOB は取り出せる鍵だけが書き出し、署名はリトルエンディアン。

use sake_cng_core::{Algorithm, BlobType, Hash, Key, Padding, word};
use sake_save::Save;

use crate::key::{KP_PERMISSIONS, PERMISSIONS, PERMIT_EXPORT, Param, Refused};
use crate::public_key::{Export, RsaPublic, export_request};

#[cfg(test)]
mod tests;

/// PRIVATEKEYBLOB。
const PRIVATE_BLOB: u32 = 7;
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
/// CryptSignHash の旗 CRYPT_NOHASHOID。
const NO_HASH_OID: u32 = 1;
/// 断ると測った署名の旗。
const REFUSED_SIGN_FLAG: u32 = 0x1234;
/// BCRYPT_PAD_PKCS1。
const PAD_PKCS1: u32 = 2;
/// BCRYPT の RSA の並びの見出しの大きさと、CryptoAPI の印 "RSA2"。
const CNG_HEADER: usize = 24;
const PRIVATE_MAGIC: u32 = 0x3241_5352;
/// 鍵の並びを受ける大きさ (16384 ビットの鍵の全ての値より大きい)。
const ROOM: usize = 1 << 15;

/// 鍵の使い道。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Spec {
    /// 鍵交換。
    #[save(1)]
    Exchange,
    /// 署名。
    #[save(2)]
    Signature,
}

impl Spec {
    /// `CryptGetUserKey`・`CryptSignHash` の鍵の番号 `number`。
    ///
    /// # 契約
    /// - 拒む: AT_KEYEXCHANGE と AT_SIGNATURE でなければ `None`
    /// - 後: その使い道 @test(requests_follow_the_flags)
    ///
    /// 篩型で絞らない: ゲストの値はどれでも (比べるだけ)
    #[must_use]
    pub const fn of(number: u32) -> Option<Spec> {
        match number {
            AT_KEYEXCHANGE => Some(Spec::Exchange),
            AT_SIGNATURE => Some(Spec::Signature),
            _ => None,
        }
    }

    const fn algorithm(self) -> u32 {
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
    bits: u32,
    /// 取り出せるか。
    exportable: bool,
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
    ///
    /// 篩型で絞らない: ゲストの値はどれでも (比べるだけ)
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

/// RSA の鍵の組。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct RsaPrivate {
    /// 使い道。
    #[save(1)]
    spec: Spec,
    /// 取り出せるか。
    #[save(2)]
    exportable: bool,
    /// BCRYPT_RSAKEY_BLOB の RSA2 の形。
    #[save(3)]
    secret: Vec<u8>,
}

/// BCRYPT の並びの数 (ビッグエンディアン) を、長さ `lengths` に分ける。
fn numbers<const N: usize>(blob: &[u8], lengths: [usize; N]) -> Option<[&[u8]; N]> {
    let mut rest = blob.get(CNG_HEADER..)?;
    let mut parts = Vec::with_capacity(N);
    for length in lengths {
        let (head, tail) = rest.split_at_checked(length)?;
        parts.push(head);
        rest = tail;
    }
    <[&[u8]; N]>::try_from(parts).ok()
}

/// 見出しの `at` バイト目の長さ。
fn length(blob: &[u8], at: usize) -> Option<usize> {
    usize::try_from(word(blob, at)?).ok()
}

/// ハッシュの値の署名の求め。
#[derive(Clone, Copy, Debug)]
pub struct Signing<'a> {
    /// ハッシュの種類。
    pub named: Hash,
    /// ハッシュの値。
    pub digest: &'a [u8],
    /// 旗。
    pub flags: u32,
}

/// 署名の旗の確かめ。
///
/// # 契約
/// - 拒む: 0x1234 は [`Refused::Flags`]、0 と CRYPT_NOHASHOID でない旗は測っていない
/// - 後: DigestInfo を付けるか @test(requests_follow_the_flags)
///
/// 篩型で絞らない: ゲストの値はどれでも (比べるだけ)
pub const fn sign_flags(flags: u32) -> Result<bool, Refused> {
    match flags {
        0 => Ok(true),
        NO_HASH_OID => Ok(false),
        REFUSED_SIGN_FLAG => Err(Refused::Flags),
        _ => Err(Refused::Unmeasured),
    }
}

impl RsaPrivate {
    /// 種 `seed` で形 `plan` の鍵の組を作る。
    ///
    /// # 契約
    /// - 後: 同じ形と種は同じ鍵 @test(a_made_key_signs_what_it_verifies)
    ///
    /// 篩型で絞らない: 種はどの値でも (乱数の元にするだけ)
    #[must_use]
    pub fn generate(Plan { spec, bits, exportable }: Plan, seed: [u8; 32]) -> Option<RsaPrivate> {
        let key = Key::generate_rsa(bits, seed)?;
        let secret = key.export(BlobType::RsaPrivate, Some(ROOM))?.bytes?;
        Some(RsaPrivate { spec, exportable, secret })
    }

    /// 公開の部分。
    ///
    /// # 契約
    /// - 後: この鍵の使い道の PUBLICKEYBLOB の鍵 @test(a_made_key_signs_what_it_verifies)
    #[must_use]
    pub fn public(&self) -> Option<RsaPublic> {
        let [exponent, modulus] = numbers(&self.secret, [length(&self.secret, 8)?, length(&self.secret, 12)?])?;
        let mut small = [0; 4];
        for (slot, byte) in small.iter_mut().zip(exponent.iter().rev()) {
            *slot = *byte;
        }
        Some(RsaPublic {
            algorithm: self.spec.algorithm(),
            bits: word(&self.secret, 4)?,
            exponent: u32::from_le_bytes(small),
            modulus: modulus.iter().rev().copied().collect(),
        })
    }

    /// PRIVATEKEYBLOB。
    ///
    /// # 契約
    /// - 拒む: 取り出せない鍵は [`Refused::KeyState`]
    /// - 後: 法・素数・CRT の値・秘密の指数をリトルエンディアンで並べた並び @test(a_made_key_signs_what_it_verifies)
    pub fn blob(&self) -> Result<Vec<u8>, Refused> {
        if !self.exportable {
            return Err(Refused::KeyState);
        }
        self.full().ok_or(Refused::Unmeasured)
    }

    fn full(&self) -> Option<Vec<u8>> {
        let key = self.key()?;
        let full = key.export(BlobType::RsaFull, Some(ROOM))?.bytes?;
        let [exponent_length, modulus, first, second] = [8, 12, 16, 20].map(|at| length(&full, at));
        let (exponent_length, modulus, first, second) = (exponent_length?, modulus?, first?, second?);
        let parts = [modulus, first, second, first, second, first, modulus];
        let public = self.public()?.blob();
        let mut blob = public.get(..20)?.to_vec();
        *blob.first_mut()? = PRIVATE_BLOB.to_le_bytes()[0];
        blob.splice(8..12, PRIVATE_MAGIC.to_le_bytes());
        let mut rest = full.get(CNG_HEADER.checked_add(exponent_length)?..)?;
        for size in parts {
            let (head, tail) = rest.split_at_checked(size)?;
            blob.extend(head.iter().rev());
            rest = tail;
        }
        Some(blob)
    }

    fn key(&self) -> Option<Key> {
        Key::import(Algorithm::Rsa, BlobType::RsaPrivate, &self.secret)?.ok()
    }

    /// 署名の長さ (法のバイト数)。
    ///
    /// # 契約
    /// - 後: 法のバイト数 @test(a_made_key_signs_what_it_verifies)
    #[must_use]
    pub fn size(&self) -> Option<usize> {
        length(&self.secret, 12)
    }

    /// PKCS#1 v1.5 の署名 (リトルエンディアン)。
    ///
    /// # 契約
    /// - 拒む: [`sign_flags`] の断る旗
    /// - 後: 旗 0 は DigestInfo の付いた、CRYPT_NOHASHOID は付かない署名 @test(a_made_key_signs_what_it_verifies)
    pub fn sign(&self, Signing { named, digest, flags }: Signing<'_>) -> Result<Vec<u8>, Refused> {
        let named = sign_flags(flags)?.then_some(named);
        let signed = self.size().zip(self.key()).and_then(|(size, key)| key.sign(Padding::Pkcs1(named), key.public().pad_flags(PAD_PKCS1), digest, Some(size), [0; 32]));
        let mut bytes = signed.and_then(|output| output.bytes).ok_or(Refused::Unmeasured)?;
        bytes.reverse();
        Ok(bytes)
    }

    /// 断る書き出しが受け取り先に残すバイト列。取り出せない鍵の PRIVATEKEYBLOB は、BLOBHEADER の初めを書いてから断る。
    ///
    /// # 契約
    /// - 後: その組なら並びの種類と版、他は無い @test(a_made_key_signs_what_it_verifies)
    ///
    /// 篩型で絞らない: 求めはどの値でも (比べるだけ)
    #[must_use]
    pub const fn left_behind(&self, Export { kind, flags }: Export) -> Option<[u8; 4]> {
        match (kind, flags, self.exportable) {
            (PRIVATE_BLOB, 0, false) => Some([0x07, 0x02, 0, 0]),
            _ => None,
        }
    }

    /// `CryptExportKey` の並び。
    ///
    /// # 契約
    /// - 拒む: [`export_request`] の断りと、取り出せない鍵の PRIVATEKEYBLOB ([`Refused::KeyState`])
    /// - 後: PUBLICKEYBLOB か PRIVATEKEYBLOB @test(a_made_key_signs_what_it_verifies)
    pub fn export(&self, request: Export) -> Result<Vec<u8>, Refused> {
        match export_request(request) {
            Ok(()) => self.public().map(|public| public.blob()).ok_or(Refused::Unmeasured),
            Err(Refused::KeyState) if request.kind == PRIVATE_BLOB => self.blob(),
            Err(refused) => Err(refused),
        }
    }

    /// 項目 `which` の値。
    ///
    /// # 契約
    /// - 後: 公開鍵の項目と同じで、取り出せる鍵の許可は CRYPT_EXPORT を足す @test(a_made_key_signs_what_it_verifies)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[must_use]
    pub fn param(&self, which: u32) -> Param {
        if which == KP_PERMISSIONS && self.exportable {
            return Param::Value((PERMISSIONS | PERMIT_EXPORT).to_le_bytes().to_vec());
        }
        match self.public() {
            Some(public) => public.param(which),
            None => Param::Unmeasured,
        }
    }
}
