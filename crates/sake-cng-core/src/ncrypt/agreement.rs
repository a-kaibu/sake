//! `NCryptSecretAgreement` と `NCryptDeriveKey` (ECDH)。
//!
//! 全て Windows 実機 (guest/ncryptecdh.golden) で測った順で断る。合意した値は x 座標 (ビッグエンディアン) で持つ。
//!
//! 鍵の導出は "TRUNCATE" (値をリトルエンディアンで)、"HASH" (前置き・値・後置きのハッシュ)、"HMAC" (同じものの HMAC) を作る。
//! "TLS_PRF" と "SP800_56A_CONCAT" は引数の無い呼び出しの失敗だけを返す。

use sake_ordered::BTreeMap;

use super::{BAD_ALGORITHM, NO_KEY, NO_PERMISSION, NcryptKeys, SILENT, Slot};
use crate::blob::ECC_HEADER;
use crate::running::Running;
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER, NOT_SUPPORTED, NULL_REF, SUCCESS};
use crate::{Algorithm, Hash, ecc};

/// 仕上げていない鍵を秘密の鍵にしたときの Windows の答え (STATUS_ACCESS_VIOLATION)。
pub const ACCESS_VIOLATION: u32 = 0xC000_0005;

/// 合意の値を鍵の HMAC の鍵にする旗 (KDF_USE_SECRET_AS_HMAC_KEY_FLAG)。
const SECRET_IS_KEY: u32 = 1;

/// NCryptBuffer の種類: ハッシュの名前。
const HASH_ALGORITHM: u32 = 0;
/// NCryptBuffer の種類: ハッシュの前に足すもの。
const PREPEND: u32 = 1;
/// NCryptBuffer の種類: ハッシュの後に足すもの。
const APPEND: u32 = 2;
/// NCryptBuffer の種類: HMAC の鍵。
const HMAC_KEY: u32 = 3;

/// `NCryptSecretAgreement` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Agreeing {
    /// 秘密の鍵のハンドル。
    pub private: u32,
    /// 相手の鍵のハンドル。
    pub public: u32,
    /// 旗。
    pub flags: u32,
}

/// `NCryptSecretAgreement` の答え。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Agreed {
    /// SECURITY_STATUS。
    pub status: u32,
    /// 鍵のハンドルを二つ指していた (最後のエラーを 0 にする)。
    pub on_keys: bool,
    /// 書き出すハンドル。失敗なら `None` で、出力先に触れない。
    pub secret: Option<u32>,
}

/// NCryptBuffer 一つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    /// BufferType。
    pub kind: u32,
    /// pvBuffer の中身。
    pub value: Vec<u8>,
}

/// `NCryptDeriveKey` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Deriving<'a> {
    /// pwszKDF。NULL は `None`。
    pub kdf: Option<&'a [u16]>,
    /// pParameterList の中身。NULL なら空。
    pub parameters: &'a [Parameter],
    /// 旗。
    pub flags: u32,
    /// 出力先の大きさ。出力先が NULL なら `None`。
    pub room: Option<usize>,
}

/// `NCryptDeriveKey` の答え。最後のエラーは変えない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Derived {
    /// SECURITY_STATUS。
    pub status: u32,
    /// 大きさの出力先へ書く値。書かなければ `None`。
    pub length: Option<usize>,
    /// 出力先へ書くバイト列。
    pub bytes: Option<Vec<u8>>,
}

impl Derived {
    const fn failed(status: u32) -> Self {
        Self { status, length: Some(0), bytes: None }
    }

    const fn untouched(status: u32) -> Self {
        Self { status, length: None, bytes: None }
    }
}

/// 鍵の導出の方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kdf {
    Raw,
    Hash,
    Hmac,
}

fn name_is(name: &[u16], text: &str) -> bool {
    name.iter().copied().eq(text.encode_utf16())
}

/// HASH か HMAC の引数のハッシュ。名前が無ければ SHA1、知らない名前は `None`。
fn hash_of(parameters: &[Parameter]) -> Option<Hash> {
    let Some(first) = parameters.iter().find(|parameter| parameter.kind == HASH_ALGORITHM) else { return Some(Hash::Sha1) };
    let mut units = Vec::new();
    let (pairs, _) = first.value.as_chunks::<2>();
    for &pair in pairs {
        units.push(u16::from_le_bytes(pair));
    }
    if units.last() == Some(&0) {
        units.pop();
    }
    Hash::named(&units)
}

/// 種類 `kind` の引数の中身を、渡された順に並べたもの。
fn joined(parameters: &[Parameter], kind: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    for parameter in parameters {
        if parameter.kind == kind {
            bytes.extend_from_slice(&parameter.value);
        }
    }
    bytes
}

/// `parts` を順に足したハッシュの値。
fn digest(mut running: Running, parts: &[&[u8]]) -> Vec<u8> {
    for part in parts {
        running.add(part);
    }
    running.value()
}

/// 長さだけを聞く呼び出しの答え。HMAC は鍵の有無を見ない。
fn length_of(kdf: Kdf, secret: &[u8], parameters: &[Parameter]) -> Result<usize, u32> {
    Ok(match kdf {
        Kdf::Raw => secret.len(),
        Kdf::Hash | Kdf::Hmac => hash_of(parameters).ok_or(NOT_SUPPORTED)?.size(),
    })
}

/// 値 `secret` から `kdf` で作るバイト列。
fn derived(kdf: Kdf, secret: &[u8], parameters: &[Parameter], flags: u32) -> Result<Vec<u8>, u32> {
    if kdf == Kdf::Raw {
        return Ok(secret.iter().rev().copied().collect());
    }
    let hash = hash_of(parameters).ok_or(NOT_SUPPORTED)?;
    let (before, after) = (joined(parameters, PREPEND), joined(parameters, APPEND));
    let parts: [&[u8]; 3] = [&before, secret, &after];
    if kdf == Kdf::Hash {
        return Ok(digest(Running::new(hash), &parts));
    }
    let given = parameters.iter().find(|parameter| parameter.kind == HMAC_KEY);
    let key = match (given, flags & SECRET_IS_KEY != 0) {
        (Some(given), false) => given.value.as_slice(),
        (None, true) => secret,
        (Some(_), true) | (None, false) => return Err(INVALID_PARAMETER),
    };
    let (inner, mut outer) = Running::keyed(hash, key);
    outer.add(&digest(inner, &parts));
    Ok(outer.value())
}

impl NcryptKeys {
    /// `NCryptSecretAgreement` の答え。
    ///
    /// # 契約
    /// - 拒む: 渡し尽くしたハンドル、並びを持たない鍵は `None`
    /// - 後: 鍵でないハンドル、旗、秘密の鍵のアルゴリズムと公開だけの鍵と使い道、仕上げていない相手、仕上げていない秘密の鍵、相手のアルゴリズムと曲線の順の失敗か、合意した値の新しいハンドル @test(both_sides_agree) @test(sake::guests ncryptecdh::the_default_host_matches_windows)
    pub fn agree(&mut self, Agreeing { private, public, flags }: Agreeing) -> Option<Agreed> {
        let refused = |status| Some(Agreed { status, on_keys: true, secret: None });
        let (Some(own), Some(peer)) = (self.live.get(&private), self.live.get(&public)) else {
            return Some(Agreed { status: INVALID_HANDLE, on_keys: false, secret: None });
        };
        if flags & !SILENT != 0 {
            return refused(BAD_FLAGS);
        }
        let own_algorithm = match own {
            Slot::Unfinished(started) => started.algorithm(),
            Slot::Ready(key) => key.public().algorithm(),
        };
        let Algorithm::Ecdh { curve } = own_algorithm else { return refused(BAD_ALGORITHM) };
        if matches!(own, Slot::Ready(key) if key.secret.is_none()) {
            return refused(NO_KEY);
        }
        if !self.settings.get(&private).is_none_or(super::properties::Settings::may_agree) {
            return refused(NO_PERMISSION);
        }
        let Slot::Ready(peer) = peer else { return refused(INVALID_HANDLE) };
        let Slot::Ready(own) = own else { return refused(ACCESS_VIOLATION) };
        let secret = own.secret.as_ref()?;
        if peer.public().algorithm() != (Algorithm::Ecdh { curve }) {
            return refused(INVALID_PARAMETER);
        }
        let shared = ecc::agree(curve, secret, peer.public().blob().get(ECC_HEADER..)?)?;
        let handle = self.next_handle()?;
        self.secrets.insert(handle, Some(shared));
        Some(Agreed { status: SUCCESS, on_keys: true, secret: Some(handle) })
    }

    /// `NCryptDeriveKey` の答え。`result` は大きさの出力先が NULL でないこと。
    ///
    /// # 契約
    /// - 拒む: 引数のある "TLS_PRF" と "SP800_56A_CONCAT"、ハッシュの名前を持つ "TRUNCATE"、0x40 と他の旗の組は `None`
    /// - 後: 値でないハンドル、大きさの出力先、名前、旗、方式の順の失敗か、導出したもの。出力先が無いか大きさ 0 なら長さだけを書き、
    ///   短ければ "TRUNCATE" は値の後ろを、他は前を書く @test(derived_bytes_are_cut_to_the_room) @test(sake::guests ncryptecdh::the_default_host_matches_windows)
    #[must_use]
    pub fn derive(&self, handle: u32, result: bool, Deriving { kdf, parameters, flags, room }: Deriving) -> Option<Derived> {
        let secret = match self.secrets.get(&handle) {
            Some(Some(secret)) => secret,
            // 放した値は大きさに 0 を書く。
            Some(None) => return Some(Derived::failed(INVALID_HANDLE)),
            None => return Some(Derived::untouched(INVALID_HANDLE)),
        };
        if !result {
            return Some(Derived::untouched(NULL_REF));
        }
        let Some(name) = kdf else { return Some(Derived::untouched(NULL_REF)) };
        if flags & SILENT != 0 {
            return (flags == SILENT).then(|| Derived::failed(INVALID_PARAMETER));
        }
        if flags & !SECRET_IS_KEY != 0 {
            return Some(Derived::failed(BAD_FLAGS));
        }
        let kdf = if name_is(name, "TRUNCATE") {
            Kdf::Raw
        } else if name_is(name, "HASH") {
            Kdf::Hash
        } else if name_is(name, "HMAC") {
            Kdf::Hmac
        } else if name_is(name, "TLS_PRF") || name_is(name, "SP800_56A_CONCAT") {
            return parameters.is_empty().then(|| Derived::failed(INVALID_PARAMETER));
        } else {
            return Some(Derived::failed(NOT_SUPPORTED));
        };
        if kdf == Kdf::Raw && parameters.iter().any(|parameter| parameter.kind == HASH_ALGORITHM) {
            return None;
        }
        let Some(room) = room.filter(|&room| room != 0) else {
            return Some(match length_of(kdf, secret, parameters) {
                Ok(length) => Derived { status: SUCCESS, length: Some(length), bytes: None },
                Err(status) => Derived::failed(status),
            });
        };
        let mut value = match derived(kdf, secret, parameters, flags) {
            Ok(value) => value,
            Err(status) => return Some(Derived::failed(status)),
        };
        if room < value.len() {
            if kdf == Kdf::Raw {
                value = value.split_off(value.len().saturating_sub(room));
            } else {
                value.truncate(room);
            }
        }
        Some(Derived { status: SUCCESS, length: Some(value.len()), bytes: Some(value) })
    }
}

/// 値の表。
pub(super) type Secrets = BTreeMap<u32, Option<Vec<u8>>>;
