//! Authenticode の署名。PE の証明書の表から PKCS#7 SignedData (RFC 2315) を取り出し、署名者と証明書 (RFC 5280) に分ける。

use crate::der::{BIT_STRING, BOOLEAN, CONTEXT_0, CONTEXT_1, CONTEXT_3, INTEGER, OCTET_STRING, OID, Reader, SEQUENCE, SET, Value, oid_text};

mod types;
pub use types::{Algorithm, Attribute, Signer, Certificate, Bits, Extension, SignedData};

#[cfg(test)]
mod tests;

/// pkcs7-signedData。
const SIGNED_DATA: &str = "1.2.840.113549.1.7.2";
/// PE の任意ヘッダの印 (PE32 と PE32+)。
const PE32: u16 = 0x10b;
const PE32_PLUS: u16 = 0x20b;
/// 証明書の表のデータディレクトリの番号。
const SECURITY_DIRECTORY: u32 = 4;
/// WIN_CERT_TYPE_PKCS_SIGNED_DATA。
const PKCS_SIGNED_DATA: u16 = 2;

/// `at` からの `N` バイト。
fn array<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn half(bytes: &[u8], at: usize) -> Option<u16> {
    array(bytes, at).map(u16::from_le_bytes)
}

fn word(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(array(bytes, at)?)).ok()
}

/// PE のファイル `file` の証明書の表の、初めの PKCS#7 の署名。署名が無いか PE でなければ `None`。
#[must_use]
pub fn embedded(file: &[u8]) -> Option<&[u8]> {
    if half(file, 0)? != u16::from_le_bytes(*b"MZ") {
        return None;
    }
    let header = word(file, 0x3c)?;
    if array::<4>(file, header)? != *b"PE\0\0" {
        return None;
    }
    let optional = header.checked_add(24)?;
    let directories = match half(file, optional)? {
        PE32 => 96,
        PE32_PLUS => 112,
        _ => return None,
    };
    let count = u32::from_le_bytes(array(file, optional.checked_add(directories)?.checked_sub(4)?)?);
    if count <= SECURITY_DIRECTORY {
        return None;
    }
    let entry = optional.checked_add(directories)?.checked_add(32)?;
    let (start, size) = (word(file, entry)?, word(file, entry.checked_add(4)?)?);
    let table = file.get(start..start.checked_add(size)?)?;
    let mut at = 0_usize;
    loop {
        let length = word(table, at)?;
        let body = table.get(at.checked_add(8)?..at.checked_add(length)?)?;
        if half(table, at.checked_add(6)?)? == PKCS_SIGNED_DATA {
            return Some(body);
        }
        at = at.checked_add(length.checked_next_multiple_of(8)?.max(8))?;
    }
}

const fn one_byte(value: Value<'_>) -> Option<u8> {
    match value.body {
        &[byte] => Some(byte),
        _ => None,
    }
}

fn algorithm<'a>(reader: &mut Reader<'a>) -> Option<Algorithm<'a>> {
    let mut inner = Reader::new(reader.expect(SEQUENCE)?.body);
    let oid = oid_text(inner.expect(OID)?.body)?;
    let parameters = if inner.is_empty() { &[][..] } else { inner.value()?.all };
    Some(Algorithm { oid, parameters })
}

fn attributes(body: &[u8]) -> Option<Vec<Attribute<'_>>> {
    let mut list = Reader::new(body);
    let mut found = Vec::new();
    while !list.is_empty() {
        let mut item = Reader::new(list.expect(SEQUENCE)?.body);
        let oid = oid_text(item.expect(OID)?.body)?;
        let mut values = Reader::new(item.expect(SET)?.body);
        let mut all = Vec::new();
        while !values.is_empty() {
            all.push(values.value()?.all);
        }
        found.push(Attribute { oid, values: all });
    }
    Some(found)
}

fn signer(body: &[u8]) -> Option<Signer<'_>> {
    let mut reader = Reader::new(body);
    let version = one_byte(reader.expect(INTEGER)?)?;
    let mut named = Reader::new(reader.expect(SEQUENCE)?.body);
    let issuer = named.expect(SEQUENCE)?.all;
    let serial = named.expect(INTEGER)?.body;
    let hash = algorithm(&mut reader)?;
    let (signed_attributes, attribute_bytes) = match reader.expect(CONTEXT_0) {
        Some(set) => (attributes(set.body)?, set.all),
        None => (Vec::new(), &[][..]),
    };
    let encryption = algorithm(&mut reader)?;
    let signature = reader.expect(OCTET_STRING)?.body;
    let unsigned_attributes = match reader.expect(CONTEXT_1) {
        Some(set) => attributes(set.body)?,
        None => Vec::new(),
    };
    Some(Signer { version, issuer, serial, hash, signed_attributes, attribute_bytes, encryption, signature, unsigned_attributes })
}

/// 証明書一つ (DER の全体) を分ける。
#[must_use]
pub fn certificate(encoded: &[u8]) -> Option<Certificate<'_>> {
    let mut outer = Reader::new(Reader::new(encoded).expect(SEQUENCE)?.body);
    let signed_part = outer.expect(SEQUENCE)?;
    let mut tbs = Reader::new(signed_part.body);
    let version = match tbs.expect(CONTEXT_0) {
        Some(tagged) => one_byte(Reader::new(tagged.body).expect(INTEGER)?)?,
        None => 0,
    };
    let serial = tbs.expect(INTEGER)?.body;
    let signature_algorithm = algorithm(&mut tbs)?;
    let issuer = tbs.expect(SEQUENCE)?.all;
    let mut validity = Reader::new(tbs.expect(SEQUENCE)?.body);
    let not_before = validity.value()?;
    let not_after = validity.value()?;
    let subject = tbs.expect(SEQUENCE)?.all;
    let mut public = Reader::new(tbs.expect(SEQUENCE)?.body);
    let key_algorithm = algorithm(&mut public)?;
    let (&unused, bytes) = public.expect(BIT_STRING)?.body.split_first()?;
    // 版 2 の固有の番号は、持つ証明書の並びを測っていないので分けない。
    let extensions = match tbs.value() {
        Some(tagged) if tagged.tag == CONTEXT_3 => extensions(tagged.body)?,
        Some(_) => return None,
        None => Vec::new(),
    };
    let key = Bits { unused, bytes };
    algorithm(&mut outer)?;
    let (&spare, signature) = outer.expect(BIT_STRING)?.body.split_first()?;
    let (tbs, signature) = (signed_part.all, Bits { unused: spare, bytes: signature });
    Some(Certificate {
        encoded,
        version,
        serial,
        signature_algorithm,
        issuer,
        not_before,
        not_after,
        subject,
        key_algorithm,
        key,
        extensions,
        tbs,
        signature,
    })
}

fn extensions(body: &[u8]) -> Option<Vec<Extension<'_>>> {
    let mut list = Reader::new(Reader::new(body).expect(SEQUENCE)?.body);
    let mut found = Vec::new();
    while !list.is_empty() {
        let mut item = Reader::new(list.expect(SEQUENCE)?.body);
        let oid = oid_text(item.expect(OID)?.body)?;
        let critical = match item.expect(BOOLEAN) {
            Some(flag) => one_byte(flag)? != 0,
            None => false,
        };
        let value = item.expect(OCTET_STRING)?.body;
        found.push(Extension { oid, critical, value });
    }
    Some(found)
}

/// PKCS#7 の ContentInfo (SignedData) を分ける。後ろの詰め物は読まない。
#[must_use]
pub fn signed_data(message: &[u8]) -> Option<SignedData<'_>> {
    let mut info = Reader::new(Reader::new(message).expect(SEQUENCE)?.body);
    if oid_text(info.expect(OID)?.body)? != SIGNED_DATA {
        return None;
    }
    let mut data = Reader::new(Reader::new(info.expect(CONTEXT_0)?.body).expect(SEQUENCE)?.body);
    data.expect(INTEGER)?;
    data.expect(SET)?;
    let mut inner = Reader::new(data.expect(SEQUENCE)?.body);
    let content_type = oid_text(inner.expect(OID)?.body)?;
    let content = match inner.expect(CONTEXT_0) {
        Some(tagged) => Reader::new(tagged.body).value()?.all,
        None => &[],
    };
    let mut certificates = Vec::new();
    if let Some(set) = data.expect(CONTEXT_0) {
        let mut list = Reader::new(set.body);
        while !list.is_empty() {
            certificates.push(certificate(list.value()?.all)?);
        }
    }
    // 失効の一覧 (crls) は読み飛ばす。
    data.expect(CONTEXT_1);
    let mut list = Reader::new(data.expect(SET)?.body);
    let mut signers = Vec::new();
    while !list.is_empty() {
        signers.push(signer(list.expect(SEQUENCE)?.body)?);
    }
    Some(SignedData { content_type, content, certificates, signers })
}
