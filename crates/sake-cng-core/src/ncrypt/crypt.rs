//! `NCryptEncrypt` と `NCryptDecrypt` (RSA)。
//!
//! 全て Windows 実機 (guest/ncryptcrypt.golden) で測った順で断る。
//! 1. 鍵でないハンドルは NTE_INVALID_HANDLE (最後のエラーは変えない)。
//! 2. 旗 0x10 は NTE_INVALID_PARAMETER。
//! 3. padding info が有り、旗に詰め物 (1・2・4・8・0x20) が無いか、4 と 8 が両方立っていれば NTE_BAD_FLAGS。
//! 4. (呼び出し側) NULL の大きさの出力先と入力は 0x800706F4。
//! 5. 空の入力は NTE_INVALID_PARAMETER。
//! 6. 暗号化は仕上げていない鍵 (NTE_BAD_KEY_STATE)、旗、楕円曲線 (NTE_BAD_ALGID) の順。復号は旗、秘密の部分 (NTE_NO_KEY)、
//!    仕上げていない RSA の鍵 (NTE_INVALID_HANDLE)、楕円曲線の順で、次に法と長さの違う入力。
//! 7. 詰め物は旗の 1 (無し)、2 (PKCS1)、4 (OAEP) の順で先に立っているもの。どれも無ければ無し。8 (PSS) は padding info が
//!    無いか、他の詰め物が無ければ NTE_BAD_FLAGS。

use rsa::hazmat::{rsa_decrypt_and_check, rsa_encrypt};
use rsa::rand_core::RngCore;
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, Pkcs1v15Encrypt, RsaPrivateKey, RsaPublicKey};

use super::{Answer, BAD_ALGORITHM, BAD_KEY_STATE, BUFFER_TOO_SMALL, Flagged, NO_KEY, NcryptKeys, SILENT, Slot, refused};
use crate::blob::Key;
use crate::entropy::Entropy;
use crate::oaep::Label;
use crate::rsa_key::{self, wide};
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER, SUCCESS};
use crate::{Algorithm, Hash, Output};

/// HRESULT_FROM_WIN32(1783): 長さの有る NULL の札 (RPC が引数を詰め替えられない)。
pub const NULL_LABEL: u32 = 0x8007_06F7;

const NONE: u32 = 1;
const PKCS1: u32 = 2;
const OAEP: u32 = 4;
const PSS: u32 = 8;
/// 詰め物の引数を読ませる、もう一つの旗。
const CIPHER: u32 = 0x20;
/// NCryptEncrypt が何よりも先に断る旗。
const REFUSED_FIRST: u32 = 0x10;

/// 向き。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// `NCryptEncrypt`。
    Encrypt,
    /// `NCryptDecrypt`。
    Decrypt,
}

/// padding info の扱い。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// 読む前に断る。`on_key` は最後のエラーを 0 にする。
    Refused {
        /// SECURITY_STATUS。
        status: u32,
        /// ハンドルが鍵を指していた。
        on_key: bool,
    },
    /// BCRYPT_OAEP_PADDING_INFO として読む。
    Oaep,
    /// 読まない。
    Unread,
    /// Windows で測っていない。
    Unmeasured,
}

/// BCRYPT_OAEP_PADDING_INFO の中身。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OaepInfo {
    /// ハッシュの名前。NULL は `None`。
    pub hash: Option<Vec<u16>>,
    /// 札。
    pub label: Vec<u8>,
}

/// 渡された padding info。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Given {
    /// NULL。
    Null,
    /// 有るが読んでいない。
    Unread,
    /// OAEP として読んだもの。
    Oaep(OaepInfo),
}

/// `NCryptEncrypt` と `NCryptDecrypt` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Crypting<'a> {
    /// 向き。
    pub direction: Direction,
    /// dwFlags。
    pub flags: u32,
    /// 入力。
    pub input: &'a [u8],
    /// padding info。
    pub info: &'a Given,
    /// 出力先の大きさ。出力先が NULL なら `None`。
    pub room: Option<usize>,
}

/// 長さの有る NULL の札の答え。測っていない旗は `None`。
#[must_use]
pub const fn dangling_label(flags: u32) -> Option<u32> {
    if flags & !SILENT == OAEP { Some(NULL_LABEL) } else { None }
}

/// 使う詰め物。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Padding {
    Raw,
    Pkcs1,
    Oaep,
}

/// 旗の詰め物。受けない旗は `None`。
const fn padding(flags: u32, info: bool) -> Option<Padding> {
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

/// 出力先へ何も書かない、鍵への答え。
const fn on_key(status: u32, length: usize) -> Answer {
    Answer { output: refused(status, Some(length)), on_key: true }
}

/// 鍵の秘密と公開の部分。
struct Pair<'a> {
    key: &'a Key,
    public: RsaPublicKey,
}

impl Pair<'_> {
    fn private(&self) -> Option<RsaPrivateKey> {
        rsa_key::private_key(self.key.secret.as_deref()?)
    }
}

/// 暗号文。`None` は引数の誤り。
fn sealed(public: &RsaPublicKey, padding: Padding, info: &Given, data: &[u8], seed: [u8; 32]) -> Option<Vec<u8>> {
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
fn opened(private: &RsaPrivateKey, padding: Padding, info: &Given, data: &[u8]) -> Option<Vec<u8>> {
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

/// 暗号化の、鍵を確かめた後の答え。
fn encrypted(pair: &Pair<'_>, padding: Padding, Crypting { input, info, room, .. }: Crypting, seed: [u8; 32]) -> Answer {
    let size = pair.public.size();
    let Some(room) = room else { return on_key(SUCCESS, size) };
    if room < size {
        return on_key(BUFFER_TOO_SMALL, size);
    }
    match sealed(&pair.public, padding, info, input, seed) {
        Some(bytes) => Answer { output: Output { status: SUCCESS, length: Some(size), bytes: Some(bytes) }, on_key: true },
        None => on_key(INVALID_PARAMETER, size),
    }
}

/// 復号の、鍵と入力の長さを確かめた後の答え。
fn decrypted(pair: &Pair<'_>, padding: Padding, Crypting { input, info, room, .. }: Crypting) -> Option<Answer> {
    let private = pair.private()?;
    let size = private.size();
    if padding == Padding::Raw {
        // (詰め物の無い復号は、値を確かめる前に大きさで答える)
        let Some(room) = room else { return Some(on_key(SUCCESS, size)) };
        if room < size {
            return Some(on_key(INVALID_PARAMETER, size));
        }
        return Some(match opened(&private, padding, info, input) {
            Some(bytes) => Answer { output: Output { status: SUCCESS, length: Some(size), bytes: Some(bytes) }, on_key: true },
            None => on_key(INVALID_PARAMETER, size),
        });
    }
    let Some(mut data) = opened(&private, padding, info, input) else { return Some(on_key(INVALID_PARAMETER, 0)) };
    let length = data.len();
    let Some(room) = room else { return Some(on_key(SUCCESS, length)) };
    let (status, bytes) = if room >= length {
        (SUCCESS, Some(data))
    } else if padding == Padding::Pkcs1 && room != 0 {
        // (PKCS1 の小さい出力先には、入るだけ書く)
        data.truncate(room);
        (BUFFER_TOO_SMALL, Some(data))
    } else {
        (BUFFER_TOO_SMALL, None)
    };
    Some(Answer { output: Output { status, length: Some(length), bytes }, on_key: true })
}

impl NcryptKeys {
    /// padding info を読むかどうか。`present` は NULL でないこと。
    ///
    /// # 契約
    /// - 後: ファイルの先頭の順の 1 から 3 の答えか、読み方 @test(gates_refuse_before_reading) @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
    #[must_use]
    pub fn gate(&self, Flagged { handle, flags }: Flagged, present: bool) -> Gate {
        if !self.holds(handle) {
            Gate::Refused { status: INVALID_HANDLE, on_key: false }
        } else if flags & REFUSED_FIRST != 0 {
            Gate::Refused { status: INVALID_PARAMETER, on_key: true }
        } else if !present {
            Gate::Unread
        } else if flags & (NONE | PKCS1 | OAEP | PSS | CIPHER) == 0 || flags & (OAEP | PSS) == (OAEP | PSS) {
            // (OAEP と PSS を両方立てた padding info は読み方が決まらない)
            Gate::Refused { status: BAD_FLAGS, on_key: true }
        } else if flags & CIPHER != 0 {
            Gate::Unmeasured
        } else if flags & OAEP != 0 {
            Gate::Oaep
        } else {
            Gate::Unread
        }
    }

    /// `NCryptEncrypt` と `NCryptDecrypt` の、[`NcryptKeys::gate`] と引数の確かめの後の答え。`seed` は詰め物の乱数の種。
    ///
    /// # 契約
    /// - 拒む: 鍵でないハンドル、測っていない組 (空の入力と受けない旗、公開だけの楕円曲線の鍵、復号を許さない鍵) は `None`
    /// - 後: ファイルの先頭の順の 5 から 7 の答え @test(what_is_sealed_opens) @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
    #[must_use]
    pub fn crypt(&self, handle: u32, request: Crypting, seed: [u8; 32]) -> Option<Answer> {
        let Crypting { direction, flags, input, info, .. } = request;
        let slot = self.live.get(&handle)?;
        let padding = padding(flags, *info != Given::Null);
        if input.is_empty() {
            padding?;
            return Some(on_key(INVALID_PARAMETER, 0));
        }
        let key = match (direction, slot) {
            (Direction::Encrypt, Slot::Unfinished(_)) => return Some(on_key(BAD_KEY_STATE, 0)),
            (Direction::Decrypt, Slot::Unfinished(_)) if padding.is_none() => return Some(on_key(BAD_FLAGS, 0)),
            (Direction::Decrypt, Slot::Unfinished(started)) => {
                let status = match started.algorithm() {
                    Algorithm::Rsa => INVALID_HANDLE,
                    Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } => BAD_ALGORITHM,
                };
                return Some(on_key(status, 0));
            }
            (Direction::Encrypt | Direction::Decrypt, Slot::Ready(key)) => key,
        };
        let Some(padding) = padding else { return Some(on_key(BAD_FLAGS, 0)) };
        if key.public().algorithm() != Algorithm::Rsa {
            key.secret.as_ref()?;
            return Some(on_key(BAD_ALGORITHM, 0));
        }
        let (exponent, modulus) = rsa_key::public_parts(key.public().blob())?;
        let pair = Pair { key, public: rsa_key::public_key(exponent, modulus)? };
        match direction {
            Direction::Encrypt => Some(encrypted(&pair, padding, request, seed)),
            Direction::Decrypt => {
                if key.secret.is_none() {
                    return Some(on_key(NO_KEY, 0));
                }
                if !self.settings.get(&handle).is_none_or(super::properties::Settings::may_decrypt) {
                    return None;
                }
                if input.len() != pair.public.size() {
                    return Some(on_key(INVALID_PARAMETER, 0));
                }
                decrypted(&pair, padding, request)
            }
        }
    }
}
