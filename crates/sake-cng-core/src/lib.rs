//! CNG の公開鍵: アルゴリズムの名前、鍵の並び (BCRYPT_RSAKEY_BLOB・BCRYPT_ECCKEY_BLOB) の読み書き、署名の確かめ。
//!
//! 全て Windows 実機 (guest/bcryptkey.golden) で測った。測っていない使い方は `None` で答え、呼び出し側が拒む。

use sake_save::Save;

mod blob;
mod ecc;
mod entropy;
pub mod hashing;
mod running;
mod rsa_key;
mod sign;
pub mod ncrypt;
pub mod oaep;
pub mod storage;
mod table;
mod verify;

pub use blob::{BlobType, Imported, Key, PublicKey, blob_type, word};
pub use sign::{Output, Request, Unfinished};
pub use running::Running;
pub use table::{Held, Keys};
pub use verify::{EcdsaSignature, Hash, InfoForm, PadFlags, Padding, Pkcs1Signature};

/// STATUS_SUCCESS。
pub const SUCCESS: u32 = 0;
/// STATUS_INVALID_HANDLE。
pub const INVALID_HANDLE: u32 = 0xC000_0008;
/// STATUS_INVALID_PARAMETER。
pub const INVALID_PARAMETER: u32 = 0xC000_000D;
/// STATUS_BUFFER_TOO_SMALL。
pub const BUFFER_TOO_SMALL: u32 = 0xC000_0023;
/// STATUS_NOT_SUPPORTED。
pub const NOT_SUPPORTED: u32 = 0xC000_00BB;
/// STATUS_INVALID_SIGNATURE。
pub const INVALID_SIGNATURE: u32 = 0xC000_A000;
/// NTE_BAD_DATA (読めない鍵の並び)。
pub const BAD_DATA: u32 = 0x8009_0005;

/// 楕円曲線。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub enum Curve {
    /// NIST P-256。
    #[save(1)]
    P256,
    /// NIST P-384。
    #[save(2)]
    P384,
    /// NIST P-521。
    #[save(3)]
    P521,
}

impl Curve {
    /// 曲線のビット数。
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Curve::P256 => 256,
            Curve::P384 => 384,
            Curve::P521 => 521,
        }
    }

    /// 座標一つと署名の半分のバイト数。
    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Curve::P256 => 32,
            Curve::P384 => 48,
            Curve::P521 => 66,
        }
    }
}

/// 公開鍵のアルゴリズム。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub enum Algorithm {
    /// "RSA"。
    #[save(1)]
    Rsa,
    /// "ECDSA_P256"・"ECDSA_P384"・"ECDSA_P521"。
    #[save(2)]
    Ecdsa {
        /// 曲線。
        #[save(1)]
        curve: Curve,
    },
    /// "ECDH_P256"・"ECDH_P384"・"ECDH_P521" (ncrypt の鍵の保管の提供者だけ)。
    #[save(3)]
    Ecdh {
        /// 曲線。
        #[save(1)]
        curve: Curve,
    },
}

/// 名前の付いたアルゴリズム。
const NAMES: [(&str, Algorithm); 4] = [
    ("RSA", Algorithm::Rsa),
    ("ECDSA_P256", Algorithm::Ecdsa { curve: Curve::P256 }),
    ("ECDSA_P384", Algorithm::Ecdsa { curve: Curve::P384 }),
    ("ECDSA_P521", Algorithm::Ecdsa { curve: Curve::P521 }),
];

/// 鍵の合意のアルゴリズムの名前。ncrypt の鍵の保管の提供者が持つ。
const AGREEMENT_NAMES: [(&str, Algorithm); 3] = [
    ("ECDH_P256", Algorithm::Ecdh { curve: Curve::P256 }),
    ("ECDH_P384", Algorithm::Ecdh { curve: Curve::P384 }),
    ("ECDH_P521", Algorithm::Ecdh { curve: Curve::P521 }),
];

/// アルゴリズムの名前の答え。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    /// 公開鍵のアルゴリズム。
    Known(Algorithm),
    /// 大文字と小文字だけが違う名前 (STATUS_NOT_SUPPORTED)。
    OtherCase,
}

/// `name` のアルゴリズム。
///
/// # 契約
/// - 拒む: 公開鍵のアルゴリズムの名前でなければ `None`
/// - 後: 字が同じなら `Known`、ASCII の大文字と小文字だけが違えば `OtherCase` @test(names_are_exact)
#[must_use]
pub fn algorithm_named(name: &[u16]) -> Option<Named> {
    found_in(&NAMES, name)
}

/// 鍵の保管の提供者が作れる、`name` のアルゴリズム。[`algorithm_named`] の名前と鍵の合意の名前。
///
/// # 契約
/// - 後: [`algorithm_named`] と同じ読み方 @test(stored_names_add_the_agreements)
#[must_use]
pub fn stored_algorithm_named(name: &[u16]) -> Option<Named> {
    found_in(&NAMES, name).or_else(|| found_in(&AGREEMENT_NAMES, name))
}

fn found_in(table: &[(&str, Algorithm)], name: &[u16]) -> Option<Named> {
    table.iter().find_map(|&(text, algorithm)| {
        if name.iter().copied().eq(text.encode_utf16()) {
            return Some(Named::Known(algorithm));
        }
        let same = |(&unit, byte): (&u16, u8)| unit == u16::from(byte) || unit == u16::from(byte.to_ascii_lowercase());
        (name.len() == text.len() && name.iter().zip(text.bytes()).all(same)).then_some(Named::OtherCase)
    })
}

#[cfg(test)]
mod tests;
