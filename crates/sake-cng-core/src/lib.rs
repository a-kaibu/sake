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
    P256,
    /// NIST P-384。
    P384,
    /// NIST P-521。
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
    Rsa,
    /// "ECDSA_P256"・"ECDSA_P384"・"ECDSA_P521"。
    Ecdsa {
        /// 曲線。
        curve: Curve,
    },
    /// "ECDH_P256"・"ECDH_P384"・"ECDH_P521" (ncrypt の鍵の保管の提供者だけ)。
    Ecdh {
        /// 曲線。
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

/// プログラムの番地の欄の幅。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointers {
    /// 32 ビットのプログラム。
    Four,
    /// x64 のプログラム。
    Eight,
}

impl Pointers {
    /// 番地の欄のバイト数。
    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Self::Four => 4,
            Self::Eight => 8,
        }
    }

    /// `at` から番地の欄を一つ越えた番地 (PSS の cbSalt、OAEP の pbLabel)。
    #[must_use]
    pub const fn after_one(self, at: u32) -> u32 {
        match self {
            Self::Four => at.wrapping_add(4),
            Self::Eight => at.wrapping_add(8),
        }
    }

    /// `at` から番地の欄を二つ越えた番地 (OAEP の cbLabel)。
    #[must_use]
    pub const fn after_two(self, at: u32) -> u32 {
        self.after_one(self.after_one(at))
    }

    /// `at` の NCryptBuffer の次の NCryptBuffer の番地 (二つの DWORD と番地の欄)。
    #[must_use]
    pub const fn after_buffer(self, at: u32) -> u32 {
        self.after_one(at.wrapping_add(8))
    }

    /// 4 GiB より下の番地か値 `value` を、欄の幅で `out` に足す。
    pub fn put(self, out: &mut Vec<u8>, value: u32) {
        match self {
            Self::Four => out.extend(value.to_le_bytes()),
            Self::Eight => out.extend(u64::from(value).to_le_bytes()),
        }
    }
}

/// 並びを置く場所。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    /// 置く番地。
    pub base: u32,
    /// 中の番地の欄の幅。
    pub pointers: Pointers,
}

#[cfg(test)]
mod pointer_tests {
    use proptest::prelude::*;

    use super::Pointers;

    proptest! {
        /// 欄を越える歩みは、書き足した欄のバイト数と同じ。
        #[test]
        fn stepping_over_fields_matches_what_put_writes(at in any::<u32>(), value in any::<u32>(), wide in any::<bool>()) {
            let pointers = if wide { Pointers::Eight } else { Pointers::Four };
            let mut field = Vec::new();
            pointers.put(&mut field, value);
            prop_assert_eq!(field.len(), pointers.size());
            prop_assert_eq!(&field[..4], &value.to_le_bytes()[..]);
            prop_assert!(field[4..].iter().all(|byte| *byte == 0));
            let step = u32::try_from(pointers.size()).unwrap();
            prop_assert_eq!(pointers.after_one(at), at.wrapping_add(step));
            prop_assert_eq!(pointers.after_two(at), at.wrapping_add(step).wrapping_add(step));
            prop_assert_eq!(pointers.after_buffer(at), at.wrapping_add(8).wrapping_add(step));
        }
    }
}
