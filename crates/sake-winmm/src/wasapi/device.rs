//! 終端の列挙 (IMMDeviceEnumerator)・集まり (IMMDeviceCollection)・終端 (IMMDevice・IMMEndpoint)・名前の項目 (IPropertyStore)。

mod collections;
pub(super) use self::collections::{get_count, item};
mod properties;
pub(super) use self::properties::{open_property_store, get_id, get_state, get_data_flow, get_value};
use sake::win::args::{ComObject, Flags, ValueType};
use super::{E_INVALIDARG, E_NOINTERFACE, E_POINTER, Thing, Wanted, make, put, refuse, thing, wanted};
use sake::end::End;
use sake::guest::Va;
use sake::run::Speakers;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::{S_OK, guid};
use crate::Winmm;

/// ERROR_NOT_FOUND の HRESULT (その向きの終端か、その番号の終端が無い)。
const E_NOTFOUND: u32 = 0x8007_0490;
/// 出力の終端の番号の文字列。
const ID: &str = "{0.0.0.00000000}.{73616b65-0000-4000-8000-000000000001}";
/// 番号の文字列を読む上限 (UTF-16 の単位)。
const NAME_LIMIT: usize = 256;
/// eRender。
const RENDER: u32 = 0;
/// eCapture。
const CAPTURE: u32 = 1;
/// eAll。
const BOTH: u32 = 2;
/// DEVICE_STATE_ACTIVE。
const ACTIVE: u32 = 1;
/// DEVICE_STATEMASK_ALL。
const ANY_STATE: u32 = 0xF;
/// VT_LPWSTR。
const VT_LPWSTR: u32 = 31;

/// PKEY_Device_DeviceDesc・PKEY_Device_FriendlyName の束。
const DEVICE_KEYS: [u8; 16] = guid(0xA45C254E_DF1C_4EFD_8020_67D146A850E0);
/// PKEY_DeviceInterface_FriendlyName の束。
const INTERFACE_KEYS: [u8; 16] = guid(0x026E516E_B814_414B_83CD_856D6FEF4822);

/// 名前の項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Property {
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
    const fn of(set: &[u8; 16], number: u32) -> Option<Property> {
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
    const fn text(self) -> &'static str {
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
    /// - 後: 装置の名前を含む二つは 0 @kani(wasapi_properties) @test(sake::guests wasapidev::the_default_host_matches_windows)
    const fn error(self) -> Option<WinError> {
        match self {
            Property::Description => None,
            Property::FullName | Property::Adapter => Some(WinError::SUCCESS),
        }
    }
}

/// 終端を引く引数への、作る前に決まる答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    /// 出力の終端を含む。
    Speakers,
    /// 入力の終端だけ。
    Microphones,
    /// 受けない引数。
    Refused,
}

/// EnumAudioEndpoints の向き `flow` と状態 `states` の求めるもの。
///
/// # 契約
/// - 拒む: 測っていない状態の組は `AudioStates`
/// - 後: 向きが 3 以上か、状態が 0 か 0xF より大きければ `Refused`。他は、向き 1 は `Microphones`、0 と 2 は `Speakers` @kani(wasapi_asked) @test(sake::guests wasapidev::the_default_host_matches_windows)
const fn listed(flow: u32, states: u32) -> Result<Asked, WinmmCase> {
    match (flow, states) {
        (3.., _) | (_, 0 | 0x10..) => Ok(Asked::Refused),
        (CAPTURE, ACTIVE | ANY_STATE) => Ok(Asked::Microphones),
        (_, ACTIVE | ANY_STATE) => Ok(Asked::Speakers),
        _ => Err(WinmmCase::AudioStates),
    }
}

/// 番号の文字列 `id` への GetDevice の答え。
///
/// # 契約
/// - 拒む: 測っていない形の文字列は `AudioEndpointName`
/// - 後: 出力の終端の番号なら S_OK、同じ形の他の番号なら ERROR_NOT_FOUND、波括弧で始まらなければ E_INVALIDARG @test(only_the_own_id_names_an_endpoint) @test(sake::guests wasapidev::the_default_host_matches_windows)
fn named(id: &[u16], present: bool) -> Result<u32, WinmmCase> {
    let shaped = id.len() == ID.len() && id.iter().zip(ID.encode_utf16()).all(|(unit, ours)| {
        let digit = u8::try_from(*unit).is_ok_and(|byte| byte.is_ascii_hexdigit());
        let wanted = u8::try_from(ours).is_ok_and(|byte| byte.is_ascii_hexdigit());
        if wanted { digit } else { *unit == ours }
    });
    if id.first().is_some_and(|first| *first != u16::from(b'{')) {
        return Ok(E_INVALIDARG);
    }
    if !shaped {
        return Err(WinmmCase::AudioEndpointName);
    }
    Ok(if present && id.iter().copied().eq(ID.encode_utf16()) { S_OK } else { E_NOTFOUND })
}

/// IMMDeviceEnumerator::EnumAudioEndpoints。
///
/// # 契約
/// - 拒む: 列挙する物でないポインタ、測っていない状態の組、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。受けない向きか状態なら NULL を書いて E_INVALIDARG。他は、出力の終端を求めていて仮想の装置があれば一つ、無ければ空の新しい集まりを書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, ValueType, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn enum_audio_endpoints(ctx: &mut Ctx<'_, '_, Winmm>, (this, flow, states, out): (ComObject, ValueType, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDeviceEnumerator::EnumAudioEndpoints";
    enumerator(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let speakers = match listed(flow.0, states.0).map_err(|case| unsupported(API, case))? {
        Asked::Refused => return refuse(ctx, API, out.get(), E_INVALIDARG),
        Asked::Microphones => false,
        Asked::Speakers => ctx.core().speakers == Speakers::Virtual,
    };
    let device = if speakers { Some(make(ctx, Thing::Device([None; 3]))?) } else { None };
    hand_out(ctx, API, Thing::Collection(device), out)
}

/// `this` が終端を列挙する物かを確かめる。
///
/// # 契約
/// - 拒む: 列挙する物でなければ `api` の `End`
/// - 後: 何も返さない @test(sake::guests wasapidev::the_default_host_matches_windows)
fn enumerator(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<(), End> {
    match thing(ctx, api, this)? {
        (_, Thing::Enumerator) => Ok(()),
        _ => Err(unsupported(api, WinmmCase::AudioNotObject)),
    }
}

/// IMMDeviceEnumerator::GetDefaultAudioEndpoint。
///
/// # 契約
/// - 拒む: 列挙する物でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。受けない役割 (3 以上) は出力先を残して E_INVALIDARG、受けない向き (2 以上) は NULL を書いて E_INVALIDARG。その向きの終端が無ければ NULL を書いて ERROR_NOT_FOUND。他は新しい終端を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, ValueType, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn get_default_audio_endpoint(ctx: &mut Ctx<'_, '_, Winmm>, (this, flow, role, out): (ComObject, ValueType, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDeviceEnumerator::GetDefaultAudioEndpoint";
    enumerator(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    if role.0 >= 3 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if flow.0 >= BOTH {
        return refuse(ctx, API, out.get(), E_INVALIDARG);
    }
    if flow.0 != RENDER || ctx.core().speakers != Speakers::Virtual {
        return refuse(ctx, API, out.get(), E_NOTFOUND);
    }
    hand_out(ctx, API, Thing::Device([None; 3]), out)
}

/// `thing` を新しく作って `out` に書き、S_OK を返す。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Thing, Va) -> Result<Reply, End>)]
fn hand_out(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, thing: Thing, out: Va) -> Result<Reply, End> {
    let made = make(ctx, thing)?;
    put(ctx, api, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IMMDeviceEnumerator::GetDevice。
///
/// # 契約
/// - 拒む: 列挙する物でないポインタ、NULL の出力先、読めないか測っていない形の番号 ([`named`])、書けない出力先なら `End`
/// - 後: 番号が NULL なら NULL を書いて E_POINTER。終端の番号なら新しい終端を書いて S_OK。他は NULL を書いて [`named`] の答え @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_device(ctx: &mut Ctx<'_, '_, Winmm>, (this, id, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDeviceEnumerator::GetDevice";
    enumerator(ctx, API, this.0)?;
    if id.get() == 0 {
        return refuse(ctx, API, out.get(), E_POINTER);
    }
    let Ok(Some(id)) = abi::read_wide(ctx.process(), ctx.env(), id, NAME_LIMIT).or_fault()? else {
        return Err(unsupported(API, WinmmCase::UnreadableAudioArgument));
    };
    match named(id.units(), ctx.core().speakers == Speakers::Virtual).map_err(|case| unsupported(API, case))? {
        S_OK => {
            hand_out(ctx, API, Thing::Device([None; 3]), out)
        }
        refused => refuse(ctx, API, out.get(), refused),
    }
}

/// 終端 `this` の主なポインタと、使い方ごとに開いた名前の項目。
///
/// # 契約
/// - 拒む: 終端でなければ `api` の `End`
/// - 後: 主なポインタと、使い方ごとに開いた名前の項目 @test(sake::guests wasapidev::the_default_host_matches_windows)
fn device(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<(u32, [Option<u32>; 3]), End> {
    match thing(ctx, api, this)? {
        (main, Thing::Device(store)) => Ok((main, store)),
        _ => Err(unsupported(api, WinmmCase::AudioNotObject)),
    }
}

/// IMMDevice::Activate。
///
/// # 契約
/// - 拒む: 終端でないポインタ、測っていない IID・文脈 (1・4・0x17 の他)・NULL でない引数、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。IAudioClient なら新しいクライアントを書いて S_OK で、最後のエラーは ERROR_SXS_KEY_NOT_FOUND。他は NULL を書いて E_NOINTERFACE @test(sake::guests wasapidev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va, Flags, Va, Va)) -> Result<Reply, End>)]
pub(super) fn activate(ctx: &mut Ctx<'_, '_, Winmm>, (this, iid, context, parameters, out): (ComObject, Va, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDevice::Activate";
    device(ctx, API, this.0)?;
    if !matches!(context.0, 1 | 4 | 0x17) || parameters.get() != 0 {
        return Err(unsupported(API, WinmmCase::AudioActivation));
    }
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    match wanted(ctx, API, iid.get())? {
        Wanted::Client => {}
        Wanted::Unknown | Wanted::Render => return refuse(ctx, API, out.get(), E_NOINTERFACE),
        Wanted::Enumerator | Wanted::Collection | Wanted::Device | Wanted::Endpoint | Wanted::Store | Wanted::Capture => {
            return Err(unsupported(API, WinmmCase::AudioInterface));
        }
    }
    let made = make(ctx, Thing::Client)?;
    put(ctx, API, out.get(), &made.to_le_bytes())?;
    ctx.set_last_error(WinError::SXS_KEY_NOT_FOUND)?;
    Ok(Reply::Return(S_OK))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
