//! CryptMsgGetParam が署名のメッセージから返すバイトの並び。
//!
//! Windows 実機の値は guest/sigmsg.golden。番地を含む構造体は、呼び出し側の入れ物の番地を受け取って作り、後ろに続ける値は
//! どれも 8 バイトの境に置く (CMSG_SIGNER_INFO の大きさ 808 がこの置き方と合う)。

use crate::der::OCTET_STRING;
use crate::signed::{Algorithm, Attribute, Signer, SignedData, signed_data};

#[cfg(test)]
mod tests;

/// CMSG_TYPE_PARAM。
const TYPE: u32 = 1;
/// CMSG_CONTENT_PARAM。
const CONTENT: u32 = 2;
/// CMSG_INNER_CONTENT_TYPE_PARAM。
const INNER_TYPE: u32 = 4;
/// CMSG_SIGNER_COUNT_PARAM。
const SIGNER_COUNT: u32 = 5;
/// CMSG_SIGNER_INFO_PARAM。
const SIGNER_INFO: u32 = 6;
/// CMSG_CERT_COUNT_PARAM。
const CERT_COUNT: u32 = 11;
/// これより大きい番号はどの種類でもない。
const KNOWN_LIMIT: u32 = 0x100;
/// CMSG_SIGNED。
const SIGNED_MESSAGE: u32 = 2;
/// CMSG_SIGNER_INFO の大きさ (32 ビット)。
const SIGNER_HEADER: usize = 68;
/// 後ろに続ける値の境。
const ALIGNMENT: usize = 8;

/// 読むもの。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    /// CryptMsgGetParam の種類。
    pub kind: u32,
    /// 署名者などの番号。
    pub index: u32,
    /// 値を書く入れ物の番地。
    pub base: u32,
}

/// 返せない理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// CRYPT_E_INVALID_INDEX。
    Index,
    /// CRYPT_E_INVALID_MSG_TYPE。
    Kind,
    /// 読み方を測っていない種類か中身。
    Unread,
}

/// 値の後ろに値を継ぎ足して構造体を作る。番地は `base` から数える。
struct Layout {
    base: u32,
    bytes: Vec<u8>,
}

impl Layout {
    /// 値を 8 バイトの境に置き、その番地を返す。空の値は置かずに 0。
    fn place(&mut self, value: &[u8]) -> Option<u32> {
        if value.is_empty() {
            return Some(0);
        }
        self.pad()?;
        let at = self.base.wrapping_add(u32::try_from(self.bytes.len()).ok()?);
        self.bytes.extend_from_slice(value);
        Some(at)
    }

    fn pad(&mut self) -> Option<()> {
        let aligned = self.bytes.len().checked_next_multiple_of(ALIGNMENT)?;
        self.bytes.resize(aligned, 0);
        Some(())
    }

    /// CRYPT_DATA_BLOB (大きさと番地)。
    fn blob(&mut self, value: &[u8]) -> Option<[u32; 2]> {
        let at = self.place(value)?;
        Some([u32::try_from(value.len()).ok()?, at])
    }

    fn oid(&mut self, oid: &str) -> Option<u32> {
        let mut text = oid.as_bytes().to_vec();
        text.push(0);
        self.place(&text)
    }

    /// CRYPT_ALGORITHM_IDENTIFIER。DER の NULL の引数は持たない。
    fn algorithm(&mut self, algorithm: &Algorithm<'_>) -> Option<[u32; 3]> {
        let oid = self.oid(&algorithm.oid)?;
        let parameters = if algorithm.parameters == [5, 0] { &[][..] } else { algorithm.parameters };
        let [size, at] = self.blob(parameters)?;
        Some([oid, size, at])
    }

    /// CRYPT_ATTRIBUTES (数と、CRYPT_ATTRIBUTE の列)。
    fn attributes(&mut self, attributes: &[Attribute<'_>]) -> Option<[u32; 2]> {
        let mut items = Vec::new();
        for attribute in attributes {
            let oid = self.oid(&attribute.oid)?;
            let mut blobs = Vec::new();
            for value in &attribute.values {
                blobs.push(self.blob(value)?);
            }
            let at = self.place(&words(blobs.iter().flatten()))?;
            items.push([oid, u32::try_from(blobs.len()).ok()?, at]);
        }
        let at = self.place(&words(items.iter().flatten()))?;
        Some([u32::try_from(attributes.len()).ok()?, at])
    }
}

fn words<'a>(values: impl Iterator<Item = &'a u32>) -> Vec<u8> {
    values.flat_map(|value| value.to_le_bytes()).collect()
}

/// CMSG_SIGNER_INFO。
fn signer_info(signer: &Signer<'_>, base: u32) -> Option<Vec<u8>> {
    let mut layout = Layout { base, bytes: vec![0; SIGNER_HEADER] };
    let issuer = layout.blob(signer.issuer)?;
    let serial: Vec<u8> = signer.serial.iter().rev().copied().collect();
    let serial = layout.blob(&serial)?;
    let hash = layout.algorithm(&signer.hash)?;
    let encryption = layout.algorithm(&signer.encryption)?;
    let signature = layout.blob(signer.signature)?;
    let signed = layout.attributes(&signer.signed_attributes)?;
    let unsigned = layout.attributes(&signer.unsigned_attributes)?;
    layout.pad()?;
    let version = [u32::from(signer.version)];
    let header = words(version.iter().chain(&issuer).chain(&serial).chain(&hash).chain(&encryption).chain(&signature).chain(&signed).chain(&unsigned));
    layout.bytes.get_mut(..SIGNER_HEADER)?.copy_from_slice(&header);
    Some(layout.bytes)
}

fn from_data(data: &SignedData<'_>, Request { kind, index, base }: Request) -> Result<Vec<u8>, Refused> {
    let count = |length: usize| u32::try_from(length).map(u32::to_le_bytes).map(Vec::from).map_err(|_| Refused::Unread);
    match kind {
        TYPE => Ok(SIGNED_MESSAGE.to_le_bytes().to_vec()),
        CONTENT => match data.content.first() {
            // OCTET STRING の中身は、値の中身だけを返すかを測っていない。
            Some(&tag) if tag != OCTET_STRING => Ok(data.content.to_vec()),
            _ => Err(Refused::Unread),
        },
        INNER_TYPE => Ok(data.content_type.bytes().chain([0]).collect()),
        SIGNER_COUNT => count(data.signers.len()),
        SIGNER_INFO => {
            let signer = usize::try_from(index).ok().and_then(|at| data.signers.get(at)).ok_or(Refused::Index)?;
            signer_info(signer, base).ok_or(Refused::Unread)
        }
        CERT_COUNT => count(data.certificates.len()),
        _ if kind > KNOWN_LIMIT => Err(Refused::Kind),
        _ => Err(Refused::Unread),
    }
}

/// メッセージ `message` (PKCS#7) の、`request` の値。
pub fn param(message: &[u8], request: Request) -> Result<Vec<u8>, Refused> {
    let data = signed_data(message).ok_or(Refused::Unread)?;
    from_data(&data, request)
}
