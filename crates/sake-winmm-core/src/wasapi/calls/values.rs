//! 終端を引く引数と名前の項目の、決まった答え。

use sake_num::guid;
use sake_winapi::error::WinError;

use super::{AudioCase, E_INVALIDARG, S_OK};

/// ERROR_NOT_FOUND の HRESULT (その向きの終端か、その番号の終端が無い)。
pub const E_NOTFOUND: u32 = 0x8007_0490;
/// 出力の終端の番号の文字列。
pub const ID: &str = "{0.0.0.00000000}.{73616b65-0000-4000-8000-000000000001}";
/// DEVICE_STATE_ACTIVE。
pub const ACTIVE: u32 = 1;
/// DEVICE_STATEMASK_ALL。
pub const ANY_STATE: u32 = 0xF;
/// eCapture。
const CAPTURE: u32 = 1;

/// PKEY_Device_DeviceDesc・PKEY_Device_FriendlyName の束。
const DEVICE_KEYS: [u8; 16] = guid(0xA45C_254E_DF1C_4EFD_8020_67D1_46A8_50E0);
/// PKEY_DeviceInterface_FriendlyName の束。
const INTERFACE_KEYS: [u8; 16] = guid(0x026E_516E_B814_414B_83CD_856D_6FEF_4822);

/// 名前の項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Property {
    /// PKEY_Device_DeviceDesc (終端の説明)。
    Description,
    /// PKEY_Device_FriendlyName (終端の説明と装置の名前)。
    FullName,
    /// PKEY_DeviceInterface_FriendlyName (装置の名前)。
    Adapter,
}

impl Property {
    /// 束 `set` の `number` 番の項目。
    ///
    /// # 契約
    /// - 拒む: 測っていない項目は `None`
    /// - 後: 三つの名前の項目 @kani(wasapi_properties)
    #[must_use]
    pub const fn of(set: &[u8; 16], number: u32) -> Option<Property> {
        match (*set, number) {
            (DEVICE_KEYS, 2) => Some(Property::Description),
            (DEVICE_KEYS, 14) => Some(Property::FullName),
            (INTERFACE_KEYS, 2) => Some(Property::Adapter),
            _ => None,
        }
    }

    /// 項目の値。
    ///
    /// # 契約
    /// - 後: sake の仮想の装置の名前 @test(the_full_name_joins_the_description_and_the_adapter)
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Property::Description => "Speakers",
            Property::FullName => "Speakers (sake Audio Device)",
            Property::Adapter => "sake Audio Device",
        }
    }

    /// 読んだ後の最後のエラー。
    ///
    /// # 契約
    /// - 拒む: 変えない終端の説明は `None`
    /// - 後: 装置の名前を含む二つは 0 @kani(wasapi_properties)
    #[must_use]
    pub const fn error(self) -> Option<WinError> {
        match self {
            Property::Description => None,
            Property::FullName | Property::Adapter => Some(WinError::SUCCESS),
        }
    }
}

/// 終端を引く引数への、作る前に決まる答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// 出力の終端を含む。
    Speakers,
    /// 入力の終端だけ。
    Microphones,
    /// 受けない引数。
    Refused,
}

/// EnumAudioEndpoints の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listing {
    /// 向き (EDataFlow)。
    pub flow: u32,
    /// 状態の組 (DEVICE_STATE_*)。
    pub states: u32,
}

/// EnumAudioEndpoints の向きと状態の求めるもの。
///
/// # 契約
/// - 拒む: 測っていない状態の組は `States`
/// - 後: 向きが 3 以上か、状態が 0 か 0xF より大きければ `Refused`。他は、向き 1 は `Microphones`、0 と 2 は `Speakers` @kani(wasapi_asked)
///
/// # Errors
///
/// 測っていない状態の組。
pub const fn listed(Listing { flow, states }: Listing) -> Result<Asked, AudioCase> {
    match (flow, states) {
        (3.., _) | (_, 0 | 0x10..) => Ok(Asked::Refused),
        (CAPTURE, ACTIVE | ANY_STATE) => Ok(Asked::Microphones),
        (_, ACTIVE | ANY_STATE) => Ok(Asked::Speakers),
        _ => Err(AudioCase::States),
    }
}

/// 番号の文字列 `id` への GetDevice の答え。
///
/// # 契約
/// - 拒む: 測っていない形の文字列は `EndpointName`
/// - 後: 出力の終端の番号なら S_OK、同じ形の他の番号なら ERROR_NOT_FOUND、波括弧で始まらなければ E_INVALIDARG @test(only_the_own_id_names_an_endpoint)
///
/// # Errors
///
/// 測っていない形の文字列。
pub fn named(id: &[u16], present: bool) -> Result<u32, AudioCase> {
    let shaped = id.len() == ID.len() && id.iter().zip(ID.encode_utf16()).all(|(unit, ours)| {
        let digit = u8::try_from(*unit).is_ok_and(|byte| byte.is_ascii_hexdigit());
        let wanted = u8::try_from(ours).is_ok_and(|byte| byte.is_ascii_hexdigit());
        if wanted { digit } else { *unit == ours }
    });
    if id.first().is_some_and(|first| *first != u16::from(b'{')) {
        return Ok(E_INVALIDARG);
    }
    if !shaped {
        return Err(AudioCase::EndpointName);
    }
    Ok(if present && id.iter().copied().eq(ID.encode_utf16()) { S_OK } else { E_NOTFOUND })
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
