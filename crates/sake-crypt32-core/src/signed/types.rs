//! 読んだ署名と証明書の型。

use crate::der::Value;

/// 署名の方式か要約の方式。`parameters` は無ければ空。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Algorithm<'a> {
    /// 方式の OID。
    pub oid: String,
    /// 引数の DER の全体。
    pub parameters: &'a [u8],
}

/// 属性。`values` は値の DER の全体。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute<'a> {
    /// 属性の OID。
    pub oid: String,
    /// 値の DER の全体。
    pub values: Vec<&'a [u8]>,
}

/// 署名者 (SignerInfo)。`issuer` は発行者の名前の DER の全体、`serial` は INTEGER の中身 (大きい桁から)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signer<'a> {
    /// 版。
    pub version: u8,
    /// 発行者の名前の DER の全体。
    pub issuer: &'a [u8],
    /// 通し番号の INTEGER の中身 (大きい桁から)。
    pub serial: &'a [u8],
    /// 要約の方式。
    pub hash: Algorithm<'a>,
    /// 署名した属性。
    pub signed_attributes: Vec<Attribute<'a>>,
    /// 署名した属性の DER の全体 (`[0]` のタグのまま。署名と要約はタグを SET にした列にかかる)。無ければ空。
    pub attribute_bytes: &'a [u8],
    /// 署名の暗号の方式。
    pub encryption: Algorithm<'a>,
    /// 署名の値。
    pub signature: &'a [u8],
    /// 署名していない属性。
    pub unsigned_attributes: Vec<Attribute<'a>>,
}

/// 証明書。`encoded` は全体、`issuer`・`subject` は名前の DER の全体、`serial` は INTEGER の中身、時刻は値の DER の全体。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate<'a> {
    /// 証明書の DER の全体。
    pub encoded: &'a [u8],
    /// 版 (v1 は 0)。
    pub version: u8,
    /// 通し番号の INTEGER の中身。
    pub serial: &'a [u8],
    /// 発行者の署名の方式。
    pub signature_algorithm: Algorithm<'a>,
    /// 発行者の名前の DER の全体。
    pub issuer: &'a [u8],
    /// 有効期間の始まりの時刻。
    pub not_before: Value<'a>,
    /// 有効期間の終わりの時刻。
    pub not_after: Value<'a>,
    /// 持ち主の名前の DER の全体。
    pub subject: &'a [u8],
    /// 持ち主の公開鍵の方式。
    pub key_algorithm: Algorithm<'a>,
    /// 公開鍵の BIT STRING の余りのビットの数と中身。
    pub key: Bits<'a>,
    /// 拡張。
    pub extensions: Vec<Extension<'a>>,
    /// 署名の対象 (TBSCertificate) の DER の全体。
    pub tbs: &'a [u8],
    /// 発行者の署名の値。
    pub signature: Bits<'a>,
}

/// BIT STRING。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bits<'a> {
    /// 余りのビットの数。
    pub unused: u8,
    /// 中身。
    pub bytes: &'a [u8],
}

/// 証明書の拡張。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extension<'a> {
    /// 拡張の OID。
    pub oid: String,
    /// 理解できなければ証明書を退けるか。
    pub critical: bool,
    /// 値 (OCTET STRING の中身)。
    pub value: &'a [u8],
}

/// SignedData。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedData<'a> {
    /// 署名した中身の種類。
    pub content_type: String,
    /// 署名した中身 (`[0]` の中の値の DER の全体。無ければ空)。
    pub content: &'a [u8],
    /// 入っている証明書。
    pub certificates: Vec<Certificate<'a>>,
    /// 署名者。
    pub signers: Vec<Signer<'a>>,
}
