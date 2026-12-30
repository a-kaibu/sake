//! プロパティを読む。

use sake_num::{Absent, OrAbsent as _};

use super::call::{LastError, Query, Reading, asked};
use super::{MAX_NAME, MODIFIED_SIZE, PROVIDER_IMPLEMENTATION, PROVIDER_VERSION, Property, RSA_SUPPORTED, Settings};
use crate::ncrypt::named::{MACHINE, algorithm_name};
use crate::ncrypt::{NOT_FOUND_PROPERTY, NcryptKeys, Slot};
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, NOT_SUPPORTED};
use crate::{Algorithm, Curve, Key, Pointers, word};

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

/// "UI Policy" が無いときに返す大きさ (NCRYPT_UI_POLICY: 二つの DWORD と三つの番地)。
const fn ui_policy_size(pointers: Pointers) -> usize {
    match pointers {
        Pointers::Four => 20,
        Pointers::Eight => 32,
    }
}

/// ハンドルの値。番地の幅の大きさ。
fn handle_value(handle: u32, pointers: Pointers) -> Held {
    let mut value = Vec::new();
    pointers.put(&mut value, handle);
    Held::Value(value)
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
pub(super) fn shape(slot: &Slot) -> Option<(Algorithm, u32)> {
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
fn key_value(property: Property, algorithm: Algorithm, bits: u32, (settings, pointers): (&Settings, Pointers)) -> Option<Held> {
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
        Property::Provider => handle_value(settings.provider?, pointers),
        Property::KeyType => number(0),
        Property::Window => match &settings.window {
            Some(window) if window.len() == pointers.size() => Held::Value(window.clone()),
            Some(_) => return None,
            None => Held::Failed(NOT_FOUND_PROPERTY, 0),
        },
        Property::Context => match &settings.context {
            Some(context) => Held::Value(context.clone()),
            None => Held::Failed(NOT_FOUND_PROPERTY, 0),
        },
        Property::UiPolicy => Held::Failed(NOT_FOUND_PROPERTY, ui_policy_size(pointers)),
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
            _ => key_value(property, algorithm, bits, (&settings, query.pointers))?,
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
