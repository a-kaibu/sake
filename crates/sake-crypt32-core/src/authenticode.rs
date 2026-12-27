//! 埋め込みの Authenticode の署名の確かめ: PE の要約、署名した属性、署名者と発行者の署名。根を信じるかはここで決めない。
//!
//! 答えは Windows 実機の `WinVerifyTrust` で測った (書き換えたファイルごとの戻り値は試験が持つ)。

use std::ops::Range;

use sake_cng_core::{Curve, EcdsaSignature, Hash, Pkcs1Signature};
use sha1::Sha1;
use sha2::{Sha256, Sha384, Sha512};

use crate::der::{INTEGER, OCTET_STRING, OID, Reader, SEQUENCE, SET, oid_text};
use crate::signed::{self, Certificate, SignedData, Signer};

#[cfg(test)]
mod tests;
mod timestamp;
mod judge;

pub use judge::{Judged, Status, judge};

/// SPC_INDIRECT_DATA_OBJID。
const INDIRECT_DATA: &str = "1.3.6.1.4.1.311.2.1.4";
/// messageDigest の属性。
const MESSAGE_DIGEST: &str = "1.2.840.113549.1.9.4";
/// rsaEncryption。
const RSA: &str = "1.2.840.113549.1.1.1";
/// id-ecPublicKey。
const EC: &str = "1.2.840.10045.2.1";
/// 証明書の表のデータディレクトリの番号。
const SECURITY_DIRECTORY: usize = 4;

/// 確かめた結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked<'a> {
    /// 署名が無いか、署名や署名した属性が合わないか、証明書の表の後ろに続きがある。
    Unsigned,
    /// 署名を持てる形のファイルではない。
    UnknownForm,
    /// Windows の答えを測っていない形や方式。
    Unmeasured,
    /// ファイルの中身が署名した要約と合わない。
    BadDigest,
    /// 証明書の発行者の署名が合わない。
    BadCertificate,
    /// 署名は合う。署名者の証明書から、ファイルに入っている発行者をたどった順。
    Chain(Vec<Certificate<'a>>),
}

/// ファイル `file` の署名を確かめる。
#[must_use]
pub fn check(file: &[u8]) -> Checked<'_> {
    if !file.starts_with(b"MZ") {
        // cabinet・複合ファイル・DER は署名を持てる別の形なので、答えを測るまで決めない。
        let other = file.starts_with(b"MSCF") || file.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) || file.first() == Some(&SEQUENCE);
        return if other { Checked::Unmeasured } else { Checked::UnknownForm };
    }
    let Some(layout) = Layout::of(file) else { return Checked::Unmeasured };
    if layout.table.is_empty() || layout.table.end != file.len() {
        return Checked::Unsigned;
    }
    let Some(data) = signed::embedded(file).and_then(signed::signed_data) else { return Checked::Unmeasured };
    if data.content_type != INDIRECT_DATA {
        return Checked::Unmeasured;
    }
    let Some((content_hash, recorded)) = indirect_digest(data.content) else { return Checked::Unmeasured };
    if digest(content_hash, layout.hashed.iter().filter_map(|range| file.get(range.clone()))) != recorded {
        return Checked::BadDigest;
    }
    signed_chain(&data)
}

/// 署名者一人の SignedData の、署名者の署名と発行者の署名を確かめる。
fn signed_chain<'a>(data: &SignedData<'a>) -> Checked<'a> {
    let [signer] = data.signers.as_slice() else { return Checked::Unmeasured };
    let Some(hash) = hash_named(&signer.hash.oid) else { return Checked::Unmeasured };
    let Some(first) = data.certificates.iter().position(|c| c.issuer == signer.issuer && c.serial == signer.serial) else {
        return Checked::Unmeasured;
    };
    let Some(content) = Reader::new(data.content).value() else { return Checked::Unmeasured };
    match signer_holds(signer, hash, content.body, data.certificates.get(first)) {
        Some(true) => chain(&data.certificates, first),
        Some(false) => Checked::Unsigned,
        None => Checked::Unmeasured,
    }
}

/// PE の中の、要約する範囲と証明書の表の場所。
struct Layout {
    hashed: Vec<Range<usize>>,
    table: Range<usize>,
}

fn word(file: &[u8], at: usize) -> Option<usize> {
    let bytes = file.get(at..at.checked_add(4)?)?.try_into().ok()?;
    usize::try_from(u32::from_le_bytes(bytes)).ok()
}

fn half(file: &[u8], at: usize) -> Option<usize> {
    let bytes = file.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(usize::from(u16::from_le_bytes(bytes)))
}

impl Layout {
    /// Authenticode の要約の範囲: CheckSum の欄と証明書の表のデータディレクトリを除いたヘッダ、ファイルの中の位置の順の
    /// セクション、その後ろの証明書の表でない残り。
    fn of(file: &[u8]) -> Option<Self> {
        let header = word(file, 0x3c)?;
        let optional = header.checked_add(24)?;
        let directories = match half(file, optional)? {
            0x10b => 96,
            0x20b => 112,
            _ => return None,
        };
        let entry = optional.checked_add(directories)?.checked_add(SECURITY_DIRECTORY.checked_mul(8)?)?;
        let (start, size) = (word(file, entry)?, word(file, entry.checked_add(4)?)?);
        let table = start..start.checked_add(size)?;
        let checksum = optional.checked_add(64)?;
        let headers = word(file, optional.checked_add(60)?)?;
        let mut hashed = vec![0..checksum, checksum.checked_add(4)?..entry, entry.checked_add(8)?..headers];
        let sections = optional.checked_add(half(file, header.checked_add(20)?)?)?;
        let mut raw = Vec::new();
        for index in 0..half(file, header.checked_add(6)?)? {
            let section = sections.checked_add(index.checked_mul(40)?)?;
            let (size, at) = (word(file, section.checked_add(16)?)?, word(file, section.checked_add(20)?)?);
            if size > 0 {
                raw.push(at..at.checked_add(size)?);
            }
        }
        raw.sort_by_key(|range| range.start);
        let end = raw.iter().map(|range| range.end).fold(headers, usize::max);
        hashed.extend(raw);
        if !table.is_empty() {
            hashed.push(end..table.start);
        }
        hashed.iter().all(|range| file.get(range.clone()).is_some()).then_some(Self { hashed, table })
    }
}

fn hash_named(oid: &str) -> Option<Hash> {
    match oid {
        "1.3.14.3.2.26" => Some(Hash::Sha1),
        "2.16.840.1.101.3.4.2.1" => Some(Hash::Sha256),
        "2.16.840.1.101.3.4.2.2" => Some(Hash::Sha384),
        "2.16.840.1.101.3.4.2.3" => Some(Hash::Sha512),
        _ => None,
    }
}

/// 証明書の署名の方式の要約。
fn signature_hash(oid: &str) -> Option<Hash> {
    match oid {
        "1.2.840.113549.1.1.5" => Some(Hash::Sha1),
        "1.2.840.113549.1.1.11" | "1.2.840.10045.4.3.2" => Some(Hash::Sha256),
        "1.2.840.113549.1.1.12" | "1.2.840.10045.4.3.3" => Some(Hash::Sha384),
        "1.2.840.113549.1.1.13" | "1.2.840.10045.4.3.4" => Some(Hash::Sha512),
        _ => None,
    }
}

/// `hash` で `parts` をつないだものの要約。MD5 の署名は測っていないので [`hash_named`] が出さない。
fn digest<'a>(hash: Hash, parts: impl Iterator<Item = &'a [u8]>) -> Vec<u8> {
    fn all<'a, D: sha1::Digest>(parts: impl Iterator<Item = &'a [u8]>) -> Vec<u8> {
        parts.fold(D::new(), D::chain_update).finalize().to_vec()
    }
    match hash {
        Hash::Md5 => all::<md5::Md5>(parts),
        Hash::Sha1 => all::<Sha1>(parts),
        Hash::Sha256 => all::<Sha256>(parts),
        Hash::Sha384 => all::<Sha384>(parts),
        Hash::Sha512 => all::<Sha512>(parts),
    }
}

/// SpcIndirectDataContent の messageDigest (方式と要約)。
fn indirect_digest(content: &[u8]) -> Option<(Hash, &[u8])> {
    let mut outer = Reader::new(Reader::new(content).expect(SEQUENCE)?.body);
    outer.expect(SEQUENCE)?;
    digest_info(outer.expect(SEQUENCE)?.body)
}

/// 方式の識別子と要約の並び (DigestInfo と MessageImprint の中身) から、方式と要約。
fn digest_info(body: &[u8]) -> Option<(Hash, &[u8])> {
    let mut info = Reader::new(body);
    let mut algorithm = Reader::new(info.expect(SEQUENCE)?.body);
    let hash = hash_named(&oid_text(algorithm.expect(OID)?.body)?)?;
    Some((hash, info.expect(OCTET_STRING)?.body))
}

/// 公開鍵。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Key<'a> {
    /// RSAPublicKey の DER。
    Rsa(&'a [u8]),
    /// NIST P-256 の非圧縮の点。
    P256(&'a [u8]),
    /// NIST P-384 の非圧縮の点。
    P384(&'a [u8]),
}

impl<'a> Key<'a> {
    /// 証明書の持ち主の公開鍵。測っていない方式は `None`。
    pub(crate) fn of(certificate: &Certificate<'a>) -> Option<Self> {
        let bytes = certificate.key.bytes;
        match certificate.key_algorithm.oid.as_str() {
            RSA => Some(Self::Rsa(bytes)),
            EC => match oid_text(Reader::new(certificate.key_algorithm.parameters).expect(OID)?.body)?.as_str() {
                "1.2.840.10045.3.1.7" => Some(Self::P256(bytes)),
                "1.3.132.0.34" => Some(Self::P384(bytes)),
                _ => None,
            },
            _ => None,
        }
    }

    /// `digest` (`hash` の要約) の署名 `signature` が合うか。楕円曲線の署名は r と s の DER。
    fn holds(self, hash: Hash, digest: &[u8], signature: &[u8]) -> Option<bool> {
        match self {
            Self::Rsa(bytes) => {
                let mut numbers = Reader::new(Reader::new(bytes).expect(SEQUENCE)?.body);
                let modulus = numbers.expect(INTEGER)?.body;
                // 正の数の先頭の 0 (符号のバイト) は法に入れない。
                let modulus = if modulus.first() == Some(&0) { modulus.get(1..)? } else { modulus };
                let exponent = numbers.expect(INTEGER)?.body.iter().try_fold(0_u32, |sum, &byte| sum.checked_mul(256)?.checked_add(u32::from(byte)))?;
                Some(Pkcs1Signature { exponent, modulus, named: Some(hash), digest, signature }.holds())
            }
            Self::P256(point) => ecdsa_holds(Curve::P256, point, digest, signature),
            Self::P384(point) => ecdsa_holds(Curve::P384, point, digest, signature),
        }
    }

    /// 証明書 `certificate` の発行者の署名がこの鍵のものか。測っていない方式は `None`。
    pub(crate) fn signed(self, certificate: &Certificate<'_>) -> Option<bool> {
        let hash = signature_hash(&certificate.signature_algorithm.oid)?;
        self.holds(hash, &digest(hash, std::iter::once(certificate.tbs)), certificate.signature.bytes)
    }
}

fn ecdsa_holds(curve: Curve, point: &[u8], digest: &[u8], signature: &[u8]) -> Option<bool> {
    // 圧縮していない点 (頭が 4) の座標。
    if point.first() != Some(&4) {
        return None;
    }
    let coordinates = point.get(1..)?;
    let size = usize::try_from(curve.bits().div_ceil(8)).ok()?;
    let mut numbers = Reader::new(Reader::new(signature).expect(SEQUENCE)?.body);
    let mut joined = Vec::new();
    for _ in 0..2 {
        let mut number = numbers.expect(INTEGER)?.body;
        while number.first() == Some(&0) {
            number = number.get(1..)?;
        }
        joined.resize(joined.len().checked_add(size.checked_sub(number.len())?)?, 0);
        joined.extend_from_slice(number);
    }
    Some(EcdsaSignature { curve, point: coordinates, digest, signature: &joined }.holds())
}

/// 署名者の署名が、署名した属性と中身 `content` に合うか。
fn signer_holds(signer: &Signer<'_>, hash: Hash, content: &[u8], key: Option<&Certificate<'_>>) -> Option<bool> {
    let [value] = signer.signed_attributes.iter().find(|a| a.oid == MESSAGE_DIGEST)?.values.as_slice() else { return None };
    if Reader::new(value).expect(OCTET_STRING)?.body != digest(hash, std::iter::once(content)) {
        return Some(false);
    }
    let rest = signer.attribute_bytes.get(1..)?;
    let signed = digest(hash, [&[SET][..], rest].into_iter());
    // 署名者の署名は、暗号の方式が RSA のものだけを測っている。
    match Key::of(key?)? {
        key @ Key::Rsa(_) => key.holds(hash, &signed, signer.signature),
        Key::P256(_) | Key::P384(_) => None,
    }
}

/// 署名者の証明書 `first` から、入っている発行者をたどりながら発行者の署名を確かめる。
fn chain<'a>(certificates: &[Certificate<'a>], first: usize) -> Checked<'a> {
    let Some(mut current) = certificates.get(first) else { return Checked::Unmeasured };
    let mut found = vec![current.clone()];
    loop {
        let own = current.issuer == current.subject;
        let issuer = if own { Some(current) } else { certificates.iter().find(|c| c.subject == current.issuer) };
        let Some(issuer) = issuer else { return Checked::Chain(found) };
        match Key::of(issuer).and_then(|key| key.signed(current)) {
            Some(true) => {}
            Some(false) => return Checked::BadCertificate,
            None => return Checked::Unmeasured,
        }
        if own {
            return Checked::Chain(found);
        }
        if found.len() >= certificates.len() {
            return Checked::Unmeasured;
        }
        found.push(issuer.clone());
        current = issuer;
    }
}
