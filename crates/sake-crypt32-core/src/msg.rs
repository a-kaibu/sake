//! CryptMsgGetParam が署名のメッセージから返すバイトの並び。
//!
//! Windows 実機の値は guest/sigmsg.golden。番地を含む構造体は、呼び出し側の入れ物の番地を受け取って作り、後ろに続ける値は
//! どれも 8 バイトの境に置く (CMSG_SIGNER_INFO の大きさ 808 がこの置き方と合う)。

use crate::der::OCTET_STRING;
use crate::layout::{Field, Layout, Null, array};
use sake_kernel32_core::word::Word;
use crate::signed::{Signer, SignedData, signed_data};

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
/// CMSG_SIGNER_INFO の大きさ。
const fn signer_header(word: Word) -> usize {
    match word {
        Word::Narrow => 68,
        Word::Wide => 136,
    }
}

/// 読むもの。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    /// CryptMsgGetParam の種類。
    pub kind: u32,
    /// 署名者などの番号。
    pub index: u32,
    /// 値を書く入れ物の番地。
    pub base: u32,
    /// プログラムの番地の幅。
    pub word: Word,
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

/// CMSG_SIGNER_INFO。
fn signer_info(signer: &Signer<'_>, word: Word, base: u32) -> Option<Vec<u8>> {
    let mut layout = Layout::new(word, base, signer_header(word));
    let issuer = layout.blob(signer.issuer)?;
    let serial: Vec<u8> = signer.serial.iter().rev().copied().collect();
    let serial = layout.blob(&serial)?;
    let hash = layout.algorithm(&signer.hash, Null::Dropped)?;
    let encryption = layout.algorithm(&signer.encryption, Null::Dropped)?;
    let signature = layout.blob(signer.signature)?;
    let signed = layout.attributes(&signer.signed_attributes)?;
    let unsigned = layout.attributes(&signer.unsigned_attributes)?;
    layout.pad()?;
    let version = Field::Word(u32::from(signer.version));
    let header = array(word, &[Field::Record(vec![version, issuer, serial, hash, encryption, signature, signed, unsigned])]);
    layout.finish(&header)
}

fn from_data(data: &SignedData<'_>, Request { kind, index, base, word }: Request) -> Result<Vec<u8>, Refused> {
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
            signer_info(signer, word, base).ok_or(Refused::Unread)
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
