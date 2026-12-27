//! 詰め物: 旗の選び方と、暗号文を作る・開く。

use rsa::hazmat::{rsa_decrypt_and_check, rsa_encrypt};
use rsa::rand_core::RngCore;
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, Pkcs1v15Encrypt, RsaPrivateKey, RsaPublicKey};

use super::{Given, NONE, OAEP, OaepInfo, PKCS1, PSS};
use crate::Hash;
use crate::entropy::Entropy;
use crate::ncrypt::SILENT;
use crate::oaep::Label;
use crate::rsa_key::wide;

/// 使う詰め物。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Padding {
    Raw,
    Pkcs1,
    Oaep,
}

/// 旗の詰め物。受けない旗は `None`。
pub(super) const fn padding(flags: u32, info: bool) -> Option<Padding> {
    if flags & !(NONE | PKCS1 | OAEP | PSS | SILENT) != 0 || flags & PSS != 0 && (!info || flags & (NONE | PKCS1 | OAEP) == 0) {
        return None;
    }
    Some(if flags & NONE != 0 {
        Padding::Raw
    } else if flags & PKCS1 != 0 {
        Padding::Pkcs1
    } else if flags & OAEP != 0 {
        Padding::Oaep
    } else {
        Padding::Raw
    })
}

/// 暗号文。`None` は引数の誤り。
pub(super) fn sealed(public: &RsaPublicKey, padding: Padding, info: &Given, data: &[u8], seed: [u8; 32]) -> Option<Vec<u8>> {
    let size = public.size();
    let raw = |message: &[u8]| {
        let value = BigUint::from_bytes_be(message);
        if value >= *public.n() {
            return None;
        }
        wide(&rsa_encrypt(public, &value).ok()?, size)
    };
    let mut entropy = Entropy::new(seed);
    match padding {
        // (法より長い入力は、先頭の法の長さだけを使う)
        Padding::Raw => raw(data.get(..size)?),
        Padding::Pkcs1 => public.encrypt(&mut entropy, Pkcs1v15Encrypt, data).ok(),
        Padding::Oaep => {
            let (hash, label) = label_of(info)?;
            let mut random = [0; 64];
            entropy.fill_bytes(&mut random);
            raw(&Label { hash, label }.padded(data, size, &random)?)
        }
    }
}

/// OAEP の引数のハッシュと札。名前が無いか知らなければ `None`。
fn label_of(info: &Given) -> Option<(Hash, &[u8])> {
    match info {
        Given::Oaep(OaepInfo { hash, label }) => Some((Hash::named(hash.as_deref()?)?, label)),
        Given::Null | Given::Unread => None,
    }
}

/// 法の長さの暗号文 `data` の中身。詰め物が合わなければ `None`。
pub(super) fn opened(private: &RsaPrivateKey, padding: Padding, info: &Given, data: &[u8]) -> Option<Vec<u8>> {
    let message = || {
        let value = rsa_decrypt_and_check(private, None::<&mut Entropy>, &BigUint::from_bytes_be(data)).ok()?;
        wide(&value, private.size())
    };
    if BigUint::from_bytes_be(data) >= *private.n() {
        return None;
    }
    match padding {
        Padding::Raw => message(),
        Padding::Pkcs1 => private.decrypt(Pkcs1v15Encrypt, data).ok(),
        Padding::Oaep => {
            let (hash, label) = label_of(info)?;
            Label { hash, label }.unpadded(&message()?)
        }
    }
}
