//! プロパティを書く。

use sake_num::{Absent, OrAbsent as _};

use super::call::{Change, LastError, Reading, given};
use super::read::shape;
use super::{ALL_USAGES, ATTESTATION, ATTESTATION_PARTNERS, BAD_DATA, POLICIES, Property, RSA_LENGTHS, RSA_STEP};
use crate::Algorithm;
use crate::ncrypt::{BAD_KEY_STATE, NcryptKeys, Slot};
use crate::storage::{INVALID_PARAMETER, NOT_SUPPORTED, SUCCESS};

impl NcryptKeys {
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
