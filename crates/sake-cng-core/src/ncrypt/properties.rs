//! ncrypt の鍵と提供者のプロパティ (`NCryptGetProperty`・`NCryptSetProperty`)。
//!
//! 全て Windows 実機 (guest/ncryptprop.golden) で測った。測っていない使い方は `None` で答え、呼び出し側が拒む。
//! - 長さは、断った値も覚える (作る鍵は最後に受けた長さのまま)。"Block Length" は覚えた長さから、"SignatureLength" は鍵の長さから出る。
//! - "Export Policy" の 4 と 8 は、それぞれ 1 と 2 も立てる。2 が立てば秘密の部分を書き出せる。
//! - "Key Usage" に署名 (2) が無い鍵の署名は NTE_PERM。確かめと書き出しは使い道に依らない。
//! - "Name" を初めて聞いた鍵の呼び出しは、最後のエラーを 0 にする。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::named::{MACHINE, algorithm_name};
use super::{NOT_FOUND_PROPERTY, NcryptKeys, SILENT, Slot, BUFFER_TOO_SMALL, BAD_KEY_STATE};
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER, NOT_SUPPORTED, SUCCESS};
use crate::{Algorithm, Curve, Key, Output, word};

#[cfg(test)]
mod tests;

/// NCRYPT_PERSIST_FLAG と NCRYPT_PERSIST_ONLY_FLAG。
const PERSIST: u32 = 0x8000_0000;
const PERSIST_ONLY: u32 = 0x4000_0000;
/// HRESULT_FROM_WIN32(1783): 大きさのある NULL の値。
const NULL_WITH_SIZE: u32 = 0x8007_06F7;
/// NTE_BAD_DATA。
const BAD_DATA: u32 = 0x8009_0005;

/// NCRYPT_ALLOW_KEY_AGREEMENT_FLAG。
const AGREEING: u32 = 4;
/// NCRYPT_ALLOW_DECRYPT_FLAG。
const DECRYPTING: u32 = 1;
/// 鍵の使い道の全て (NCRYPT_ALLOW_ALL_USAGES)。
const ALL_USAGES: u32 = 0x00FF_FFFF;
/// NCRYPT_ALLOW_SIGNING_FLAG。
const SIGNING: u32 = 2;
/// 鍵の証明の使い道と、それと一緒に立てられる使い道。
const ATTESTATION: u32 = 0x10;
const ATTESTATION_PARTNERS: u32 = 0x20 | 0x80 | 0x4_0000;
/// 書き出しの決まりの受ける旗。
const POLICIES: u32 = 0x1F;
/// NCRYPT_ALLOW_PLAINTEXT_EXPORT_FLAG。
const PLAINTEXT_EXPORT: u32 = 2;
/// RSA の鍵の長さの範囲と刻み。
const RSA_LENGTHS: core::ops::RangeInclusive<u32> = 512..=16_384;
const RSA_STEP: u32 = 64;
/// "Lengths" の RSA の並び: 最小・最大・刻み・既定。
const RSA_SUPPORTED: [u32; 4] = [512, 16_384, 8, 1024];
/// ソフトウェアの提供者の版と実装の種類と名前の長さの上限。
const PROVIDER_VERSION: u32 = 0x0001_0000;
const PROVIDER_IMPLEMENTATION: u32 = 0x22;
const MAX_NAME: u32 = 0x104;
/// "UI Policy" と "Modified" が無いときに返す大きさ。
const UI_POLICY_SIZE: usize = 20;
const MODIFIED_SIZE: usize = 8;

/// 鍵ごとに覚えるプロパティ。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Settings {
    /// 開いた提供者 (古い保存の鍵には無い)。
    #[save(1)]
    pub(super) provider: Option<u32>,
    /// "Length" に書いた値。
    #[save(2)]
    length: Option<u32>,
    /// "Key Usage"。
    #[save(3)]
    usage: u32,
    /// "Export Policy"。
    #[save(4)]
    policy: u32,
    /// "HWND Handle" に書いたバイト。
    #[save(5)]
    window: Option<Vec<u8>>,
    /// "Use Context" に書いたバイト。
    #[save(6)]
    context: Option<Vec<u8>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { provider: None, length: None, usage: ALL_USAGES, policy: 0, window: None, context: None }
    }
}

impl Settings {
    /// 名前の付いた鍵の置き場に残るもの (長さ・使い道・書き出しの許し)。
    pub(super) fn persisted(&self) -> Self {
        Self { length: self.length, usage: self.usage, policy: self.policy, ..Self::default() }
    }

    /// 署名に使える鍵か。
    pub(super) const fn may_sign(&self) -> bool {
        self.usage & SIGNING != 0
    }

    /// 鍵の合意に使えるか。
    pub(super) const fn may_agree(&self) -> bool {
        self.usage & AGREEING != 0
    }

    /// 復号に使えるか。
    pub(super) const fn may_decrypt(&self) -> bool {
        self.usage & DECRYPTING != 0
    }

    /// 秘密の部分を書き出せるか。
    pub(super) const fn exports_private(&self) -> bool {
        self.policy & PLAINTEXT_EXPORT != 0
    }
}

/// プロパティの名前。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    /// "Length"。
    Length,
    /// "Lengths"。
    Lengths,
    /// "Algorithm Name"。
    AlgorithmName,
    /// "Algorithm Group"。
    AlgorithmGroup,
    /// "Key Usage"。
    Usage,
    /// "Export Policy"。
    Policy,
    /// "Name"。
    Name,
    /// "Block Length"。
    Block,
    /// "SignatureLength"。
    Signature,
    /// "Provider Handle"。
    Provider,
    /// "Impl Type"。
    Implementation,
    /// "Version"。
    Version,
    /// "Key Type"。
    KeyType,
    /// "HWND Handle"。
    Window,
    /// "UI Policy"。
    UiPolicy,
    /// "ECCCurveName"。
    CurveName,
    /// "Modified"。
    Modified,
    /// "Security Descr"。
    Security,
    /// "Max Name Length"。
    MaxName,
    /// "Use Context"。
    Context,
    /// 他の名前 ("Unique Name"・"Padding Schemes" を含む。大文字と小文字を区別する)。
    Other,
}

/// プロパティの名前の表。
const NAMES: [(&str, Property); 20] = [
    ("ECCCurveName", Property::CurveName),
    ("Length", Property::Length),
    ("Lengths", Property::Lengths),
    ("Algorithm Name", Property::AlgorithmName),
    ("Algorithm Group", Property::AlgorithmGroup),
    ("Key Usage", Property::Usage),
    ("Export Policy", Property::Policy),
    ("Name", Property::Name),
    ("Block Length", Property::Block),
    ("SignatureLength", Property::Signature),
    ("Provider Handle", Property::Provider),
    ("Impl Type", Property::Implementation),
    ("Version", Property::Version),
    ("Key Type", Property::KeyType),
    ("HWND Handle", Property::Window),
    ("UI Policy", Property::UiPolicy),
    ("Modified", Property::Modified),
    ("Security Descr", Property::Security),
    ("Max Name Length", Property::MaxName),
    ("Use Context", Property::Context),
];

impl Property {
    /// 名前 `name` のプロパティ。
    ///
    /// # 契約
    /// - 後: 表の名前 (大文字と小文字を区別する) はそのプロパティ、他は [`Property::Other`] @test(names_are_case_sensitive)
    #[must_use]
    pub fn named(name: &[u16]) -> Property {
        NAMES.iter().find(|(text, _)| name.iter().copied().eq(text.encode_utf16())).map(|&(_, property)| property).absent(Absent::NotFound, Property::Other)
    }
}

/// `NCryptGetProperty` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Query {
    /// pszProperty。NULL は `None`。
    pub property: Option<Property>,
    /// 出力先の大きさ。出力先が NULL なら `None`。
    pub room: Option<usize>,
    /// cbOutput。
    pub size: usize,
    /// pcbResult が NULL でないか。
    pub counted: bool,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptSetProperty` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Change<'a> {
    /// pszProperty。NULL は `None`。
    pub property: Option<Property>,
    /// pbInput。NULL は `None`。
    pub value: Option<&'a [u8]>,
    /// cbInput。
    pub size: usize,
    /// dwFlags。
    pub flags: u32,
}

/// 最後のエラーへの書き込み。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastError {
    /// ERROR_SUCCESS にする。
    Cleared,
    /// ERROR_INVALID_SECURITY_DESCR にする。
    BadSecurityDescriptor,
}

/// プロパティの関数の答え。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// SECURITY_STATUS と、pcbResult の大きさと出力先のバイト。
    pub output: Output,
    /// 最後のエラー (書き換えるときだけ)。
    pub last_error: Option<LastError>,
}

impl Reading {
    /// 何も書かない答え。
    const fn status(status: u32, length: Option<usize>) -> Self {
        Self { output: Output { status, length, bytes: None }, last_error: None }
    }

    /// 値 `bytes` の、大きさ `room` の出力先への答え。
    fn value(bytes: Vec<u8>, room: Option<usize>) -> Self {
        match room {
            Some(room) if room < bytes.len() => Self::status(BUFFER_TOO_SMALL, Some(bytes.len())),
            Some(_) => Self { output: Output { status: SUCCESS, length: Some(bytes.len()), bytes: Some(bytes) }, last_error: None },
            None => Self::status(SUCCESS, Some(bytes.len())),
        }
    }
}

/// 値を持つか持たないかの答え。
enum Held {
    /// 値。
    Value(Vec<u8>),
    /// この失敗 (大きさ)。
    Failed(u32, usize),
}

/// 32 ビットの値。
fn number(value: u32) -> Held {
    Held::Value(value.to_le_bytes().to_vec())
}

/// 終わりの 0 の付いた UTF-16 の値。
fn text(value: &str) -> Held {
    Held::Value(value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect())
}

/// 持たないプロパティ。
const UNSUPPORTED: Held = Held::Failed(NOT_SUPPORTED, 0);

/// 鍵のビット数。
fn key_bits(key: &Key) -> Option<u32> {
    match key.public().algorithm() {
        Algorithm::Rsa => word(key.public().blob(), 4),
        Algorithm::Ecdsa { curve } | Algorithm::Ecdh { curve } => Some(curve.bits()),
    }
}

/// 鍵のアルゴリズムと長さ。
fn shape(slot: &Slot) -> Option<(Algorithm, u32)> {
    match slot {
        Slot::Unfinished(started) => Some((started.algorithm(), started.length())),
        Slot::Ready(key) => Some((key.public().algorithm(), key_bits(key)?)),
    }
}

/// 鍵の "SignatureLength"。鍵の合意の鍵は持たない。
const fn signature_length(algorithm: Algorithm, bits: u32) -> Option<u32> {
    match algorithm {
        Algorithm::Rsa => Some(bits.div_ceil(8)),
        Algorithm::Ecdsa { curve } => Some(match curve {
            Curve::P256 => 64,
            Curve::P384 => 96,
            Curve::P521 => 132,
        }),
        Algorithm::Ecdh { .. } => None,
    }
}

/// 鍵のプロパティ `property` の値。
fn key_value(property: Property, algorithm: Algorithm, bits: u32, settings: &Settings) -> Option<Held> {
    let length = settings.length.absent(Absent::Unset, bits);
    let held = match property {
        Property::Length => number(length),
        Property::Lengths => {
            let supported = match algorithm {
                Algorithm::Rsa => RSA_SUPPORTED,
                Algorithm::Ecdsa { curve } | Algorithm::Ecdh { curve } => [curve.bits(), curve.bits(), 0, curve.bits()],
            };
            Held::Value(supported.into_iter().flat_map(u32::to_le_bytes).collect())
        }
        Property::AlgorithmName => text(algorithm_name(algorithm)),
        Property::AlgorithmGroup => text(match algorithm {
            Algorithm::Rsa => "RSA",
            Algorithm::Ecdsa { .. } => "ECDSA",
            Algorithm::Ecdh { .. } => "ECDH",
        }),
        Property::Usage => number(settings.usage),
        Property::Policy => number(settings.policy),
        Property::Block => match algorithm {
            Algorithm::Rsa => number(length.div_ceil(8)),
            Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } => UNSUPPORTED,
        },
        Property::Signature => match signature_length(algorithm, bits) {
            Some(length) => number(length),
            None => Held::Failed(INVALID_HANDLE, 4),
        },
        Property::Provider => number(settings.provider?),
        Property::KeyType => number(0),
        Property::Window => match &settings.window {
            Some(window) if window.len() == 4 => Held::Value(window.clone()),
            Some(_) => return None,
            None => Held::Failed(NOT_FOUND_PROPERTY, 0),
        },
        Property::Context => match &settings.context {
            Some(context) => Held::Value(context.clone()),
            None => Held::Failed(NOT_FOUND_PROPERTY, 0),
        },
        Property::UiPolicy => Held::Failed(NOT_FOUND_PROPERTY, UI_POLICY_SIZE),
        Property::Modified => Held::Failed(NOT_FOUND_PROPERTY, MODIFIED_SIZE),
        Property::Security => Held::Failed(BAD_FLAGS, 0),
        Property::CurveName => match algorithm {
            Algorithm::Ecdh { .. } => Held::Failed(NOT_FOUND_PROPERTY, 0),
            Algorithm::Rsa | Algorithm::Ecdsa { .. } => UNSUPPORTED,
        },
        Property::Name | Property::Implementation | Property::Version | Property::MaxName | Property::Other => UNSUPPORTED,
    };
    Some(held)
}

/// 提供者のプロパティ `property` の値。
fn provider_value(property: Property) -> Held {
    match property {
        Property::Name => text("Microsoft Software Key Storage Provider"),
        Property::Implementation => number(PROVIDER_IMPLEMENTATION),
        Property::Version => number(PROVIDER_VERSION),
        Property::MaxName => number(MAX_NAME),
        Property::Context => Held::Failed(NOT_FOUND_PROPERTY, 0),
        Property::Length
        | Property::Lengths
        | Property::AlgorithmName
        | Property::AlgorithmGroup
        | Property::Usage
        | Property::Policy
        | Property::Block
        | Property::Signature
        | Property::Provider
        | Property::KeyType
        | Property::Window
        | Property::UiPolicy
        | Property::Modified
        | Property::Security
        | Property::CurveName
        | Property::Other => UNSUPPORTED,
    }
}

/// `NCryptGetProperty` の、ハンドルより後の引数の確かめ: 断る答えか、調べるプロパティ。`None` は測っていない旗。
const fn asked(Query { property, room, size, counted, flags }: Query) -> Option<Result<Property, Reading>> {
    let Some(property) = property else { return Some(Err(Reading::status(INVALID_PARAMETER, None))) };
    if !counted {
        return Some(Err(Reading::status(INVALID_PARAMETER, None)));
    }
    match flags & !SILENT {
        0 => {}
        PERSIST_ONLY => return Some(Err(Reading::status(NOT_FOUND_PROPERTY, Some(0)))),
        PERSIST | 1 => return Some(Err(Reading::status(BAD_FLAGS, Some(0)))),
        _ => return None,
    }
    if room.is_none() && size != 0 {
        return Some(Err(Reading::status(NULL_WITH_SIZE, Some(0))));
    }
    Some(Ok(property))
}

/// `NCryptSetProperty` の、ハンドルより後の引数の確かめ: 断る答えか、書くプロパティとバイト。`None` は測っていない使い方。
fn given(Change { property, value, size, flags }: Change<'_>) -> Option<Result<(Property, &[u8]), Reading>> {
    let refused = |status| Some(Err(Reading::status(status, None)));
    let Some(property) = property else { return refused(INVALID_PARAMETER) };
    match flags & !(SILENT | PERSIST) {
        0 => {}
        1 => return refused(BAD_FLAGS),
        _ => return None,
    }
    match value {
        Some(value) => Some(Ok((property, value))),
        None if size != 0 => refused(NULL_WITH_SIZE),
        None => None,
    }
}

impl NcryptKeys {
    /// 鍵のハンドル `handle` の `NCryptGetProperty` の答え。
    ///
    /// # 契約
    /// - 拒む: 鍵でないハンドル (提供者は [`provider_property`])、測っていない旗と値は `None`
    /// - 後: 値は大きさが足りなければ NTE_BUFFER_TOO_SMALL と要る大きさ @test(properties_match_a_model) @test(sake::guests ncryptprop::the_default_host_matches_windows)
    pub fn property(&mut self, handle: u32, query: Query) -> Option<Reading> {
        let (algorithm, bits) = shape(self.live.get(&handle)?)?;
        let property = match asked(query)? {
            Ok(property) => property,
            Err(reading) => return Some(reading),
        };
        let settings = self.settings.get(&handle).cloned().absent_default(Absent::Unset);
        let named = self.named.get(&handle);
        let held = match (property, named) {
            (Property::Name, Some(named)) => Held::Value(named.name.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect()),
            (Property::KeyType, Some(named)) if named.identity.machine => number(MACHINE),
            _ => key_value(property, algorithm, bits, &settings)?,
        };
        let mut reading = match held {
            Held::Value(value) => Reading::value(value, query.room),
            Held::Failed(status, length) => Reading::status(status, Some(length)),
        };
        let unnamed = property == Property::Name && !self.named.contains_key(&handle);
        let misses = unnamed || (property == Property::Signature && matches!(algorithm, Algorithm::Ecdh { .. }));
        if misses && self.first_miss() {
            reading.last_error = Some(LastError::Cleared);
        }
        Some(reading)
    }

    /// 鍵のハンドル `handle` の `NCryptSetProperty` の答え。
    ///
    /// # 契約
    /// - 拒む: 鍵でないハンドル、測っていない使い方は `None`
    /// - 後: 受けた値は次の [`NcryptKeys::property`] に現れる。断った長さも覚える @test(properties_match_a_model) @test(sake::guests ncryptprop::the_default_host_matches_windows)
    pub fn set_property(&mut self, handle: u32, change: Change) -> Option<Reading> {
        let slot = self.live.get(&handle)?;
        let (algorithm, _) = shape(slot)?;
        let (property, value) = match given(change)? {
            Ok(given) => given,
            Err(reading) => return Some(reading),
        };
        let word = <[u8; 4]>::try_from(value).ok().map(u32::from_le_bytes);
        let mut settings = self.settings.get(&handle).cloned().absent_default(Absent::Unset);
        let done = |status| Reading::status(status, None);
        let persisted = self.named.contains_key(&handle) && matches!(slot, Slot::Ready(_));
        let reading = match property {
            Property::Length | Property::Usage | Property::Policy if persisted && word.is_some() => done(BAD_KEY_STATE),
            Property::Length => match word {
                Some(length) => {
                    // 読み直しても作る鍵の長さは変わらないように、受けた長さだけを仕上げていない鍵へ書く。
                    let accepted = match algorithm {
                        Algorithm::Rsa => RSA_LENGTHS.contains(&length) && length.is_multiple_of(RSA_STEP),
                        Algorithm::Ecdsa { curve } | Algorithm::Ecdh { curve } => length == curve.bits(),
                    };
                    settings.length = Some(length);
                    if accepted && let Slot::Unfinished(started) = *slot {
                        self.live.insert(handle, Slot::Unfinished(started.with_bits(length)));
                    }
                    done(if accepted { SUCCESS } else { NOT_SUPPORTED })
                }
                None => done(BAD_DATA),
            },
            Property::Usage => match word {
                Some(usage) if usage != ALL_USAGES && usage & ATTESTATION != 0 && usage & !(ATTESTATION | ATTESTATION_PARTNERS) != 0 => done(INVALID_PARAMETER),
                Some(usage) => {
                    settings.usage = usage;
                    done(SUCCESS)
                }
                None => done(BAD_DATA),
            },
            Property::Policy => match word {
                Some(policy) if policy & !POLICIES != 0 => done(NOT_SUPPORTED),
                Some(policy) => {
                    // 保管の許し (4・8) は、同じ形の書き出しの許し (1・2) を含む。
                    settings.policy = policy | ((policy >> 2) & 3);
                    done(SUCCESS)
                }
                None => done(BAD_DATA),
            },
            Property::Window => {
                settings.window = (!value.is_empty()).then(|| value.to_vec());
                done(SUCCESS)
            }
            Property::Context => {
                settings.context = Some(if value.is_empty() { vec![0, 0] } else { value.to_vec() });
                done(SUCCESS)
            }
            Property::UiPolicy => {
                word?;
                done(INVALID_PARAMETER)
            }
            Property::Security => {
                word?;
                Reading { last_error: Some(LastError::BadSecurityDescriptor), ..done(BAD_DATA) }
            }
            Property::Lengths
            | Property::AlgorithmName
            | Property::AlgorithmGroup
            | Property::Name
            | Property::Block
            | Property::Signature
            | Property::Provider
            | Property::Implementation
            | Property::Version
            | Property::KeyType
            | Property::Modified
            | Property::MaxName
            | Property::CurveName
            | Property::Other => done(NOT_SUPPORTED),
        };
        self.settings.insert(handle, settings);
        Some(reading)
    }
}

/// 開いた提供者のハンドルの `NCryptGetProperty` の答え。
///
/// # 契約
/// - 拒む: 測っていない旗は `None`
/// - 後: ソフトウェアの提供者の値か NTE_NOT_SUPPORTED @test(a_provider_answers_every_property) @test(sake::guests ncryptprop::the_default_host_matches_windows)
#[must_use]
pub fn provider_property(query: Query) -> Option<Reading> {
    Some(match asked(query)? {
        Ok(property) => match provider_value(property) {
            Held::Value(value) => Reading::value(value, query.room),
            Held::Failed(status, length) => Reading::status(status, Some(length)),
        },
        Err(reading) => reading,
    })
}

/// 開いた提供者のハンドルの `NCryptSetProperty` の答え。
///
/// # 契約
/// - 拒む: 長さと持たない名前の他、測っていない使い方は `None`
/// - 後: NTE_NOT_SUPPORTED @test(a_provider_answers_every_property) @test(sake::guests ncryptprop::the_default_host_matches_windows)
#[must_use]
pub fn set_provider_property(change: Change) -> Option<Reading> {
    match given(change)? {
        Ok((Property::Length | Property::CurveName | Property::Other, _)) => Some(Reading::status(NOT_SUPPORTED, None)),
        Ok(_) => None,
        Err(reading) => Some(reading),
    }
}

/// NULL のハンドルへのプロパティの関数の答え。
///
/// # 契約
/// - 後: NTE_INVALID_HANDLE で何も書かない @test(a_provider_answers_every_property) @test(sake::guests ncryptprop::the_default_host_matches_windows)
#[must_use]
pub const fn null_object() -> Reading {
    Reading::status(INVALID_HANDLE, None)
}
