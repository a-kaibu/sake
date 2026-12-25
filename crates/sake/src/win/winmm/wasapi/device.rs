//! 終端の列挙 (IMMDeviceEnumerator)・集まり (IMMDeviceCollection)・終端 (IMMDevice・IMMEndpoint)・名前の項目 (IPropertyStore)。

use crate::win::args::{AccessMask, ComObject, Flags, Index, ValueType};
use super::{E_INVALIDARG, E_NOINTERFACE, E_POINTER, Thing, Wanted, make, put, refuse, thing, wanted};
use crate::end::End;
use crate::guest::Va;
use crate::run::Speakers;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::WinmmCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::{S_OK, guid};
use crate::win::winmm::{Winmm, needs};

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
const DEVICE_KEYS: [u8; 16] = guid(0xA45C_254E, 0xDF1C, 0x4EFD, [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0]);
/// PKEY_DeviceInterface_FriendlyName の束。
const INTERFACE_KEYS: [u8; 16] = guid(0x026E_516E, 0xB814, 0x414B, [0x83, 0xCD, 0x85, 0x6D, 0x6F, 0xEF, 0x48, 0x22]);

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
    ///
    /// 篩型で絞らない: 束と番号はどの値でも (表を引くだけ)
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
///
/// 篩型で絞らない: 向きと状態はどの値でも (比べるだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 集まりを作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
        Asked::Speakers => ctx.dll().speakers == Speakers::Virtual,
    };
    let device = if speakers { Some(make(ctx, Thing::Device([None; 3]))?) } else { None };
    hand_out(ctx, API, Thing::Collection(device), out)
}

/// `this` が終端を列挙する物かを確かめる。
///
/// # 契約
/// - 拒む: 列挙する物でなければ `api` の `End`
/// - 後: 何も返さない @test(sake::guests wasapidev::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 終端を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    if flow.0 != RENDER || ctx.dll().speakers != Speakers::Virtual {
        return refuse(ctx, API, out.get(), E_NOTFOUND);
    }
    hand_out(ctx, API, Thing::Device([None; 3]), out)
}

/// `thing` を新しく作って `out` に書き、S_OK を返す。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 終端を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    match named(id.units(), ctx.dll().speakers == Speakers::Virtual).map_err(|case| unsupported(API, case))? {
        S_OK => {
            hand_out(ctx, API, Thing::Device([None; 3]), out)
        }
        refused => refuse(ctx, API, out.get(), refused),
    }
}

/// 終端の集まり `this` の終端。
///
/// # 契約
/// - 拒む: 集まりでなければ `api` の `End`
/// - 後: 集まりの持つ終端 @test(sake::guests wasapidev::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn collection(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<Option<u32>, End> {
    match thing(ctx, api, this)? {
        (_, Thing::Collection(device)) => Ok(device),
        _ => Err(unsupported(api, WinmmCase::AudioNotObject)),
    }
}

/// IMMDeviceCollection::GetCount。
///
/// # 契約
/// - 拒む: 集まりでないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は終端の数を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_count(ctx: &mut Ctx<'_, '_, Winmm>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDeviceCollection::GetCount";
    let count = u32::from(collection(ctx, API, this.0)?.is_some());
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    put(ctx, API, out.get(), &count.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IMMDeviceCollection::Item。
///
/// # 契約
/// - 拒む: 集まりでないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。番号が数以上なら NULL を書いて E_INVALIDARG。他は集まりの持つ終端を書いて参照を増やし S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn item(ctx: &mut Ctx<'_, '_, Winmm>, (this, number, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDeviceCollection::Item";
    let held = collection(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    match held {
        Some(device) if number.0 == 0 => {
            ctx.dll_mut().audio.things.counted_add(device)?;
            put(ctx, API, out.get(), &device.to_le_bytes())?;
            Ok(Reply::Return(S_OK))
        }
        _ => refuse(ctx, API, out.get(), E_INVALIDARG),
    }
}

/// 終端 `this` の主なポインタと、使い方ごとに開いた名前の項目。
///
/// # 契約
/// - 拒む: 終端でなければ `api` の `End`
/// - 後: 主なポインタと、使い方ごとに開いた名前の項目 @test(sake::guests wasapidev::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クライアントを作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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

/// IMMDevice::OpenPropertyStore。
///
/// # 契約
/// - 拒む: 終端でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。使い方が 3 以上なら NULL を書いて E_INVALIDARG。他は、終端が使い方ごとに一つずつ持ち続ける名前の項目を書いて参照を増やし S_OK @test(sake::guests wasapidev::the_default_host_matches_windows) @test(sake::guests wasapiface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, AccessMask, Va)) -> Result<Reply, End>)]
pub(super) fn open_property_store(ctx: &mut Ctx<'_, '_, Winmm>, (this, access, out): (ComObject, AccessMask, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDevice::OpenPropertyStore";
    let (main, mut held) = device(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let Some(kept) = usize::try_from(access.0).ok().and_then(|access| held.get_mut(access)) else {
        return refuse(ctx, API, out.get(), E_INVALIDARG);
    };
    let known = *kept;
    let store = if let Some(store) = known { store } else { make(ctx, Thing::Store)? };
    if known.is_none() {
        *kept = Some(store);
        ctx.dll_mut().audio.things.counted_put(main, Thing::Device(held))?;
    }
    ctx.dll_mut().audio.things.counted_add(store)?;
    put(ctx, API, out.get(), &store.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// `text` の、CoTaskMemAlloc の新しい UTF-16 の文字列。
///
/// # 契約
/// - 拒む: ヒープから取れなければ `End`
/// - 後: 終わりの 0 の付いた文字列の番地 @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず、番地はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, &str) -> Result<u32, End>)]
fn string(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, text: &str) -> Result<u32, End> {
    let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    needs::task_block(ctx, api, &bytes)
}

/// IMMDevice::GetId。
///
/// # 契約
/// - 拒む: 終端でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は番号の新しい文字列を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_id(ctx: &mut Ctx<'_, '_, Winmm>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IMMDevice::GetId";
    device(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let text = string(ctx, API, ID)?;
    put(ctx, API, out.get(), &text.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IMMDevice::GetState。
///
/// # 契約
/// - 拒む: 終端でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は DEVICE_STATE_ACTIVE を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_state(ctx: &mut Ctx<'_, '_, Winmm>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IMMDevice::GetState", (this, out), ACTIVE)
}

/// IMMEndpoint::GetDataFlow。
///
/// # 契約
/// - 拒む: 終端でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は eRender を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_data_flow(ctx: &mut Ctx<'_, '_, Winmm>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IMMEndpoint::GetDataFlow", (this, out), RENDER)
}

/// 終端 `this` の変わらない語 `word` を `out` へ書く。
///
/// # 契約
/// - 拒む: 終端でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は `word` を書いて S_OK @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, (ComObject, Va), u32) -> Result<Reply, End>)]
fn told(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, (this, out): (ComObject, Va), word: u32) -> Result<Reply, End> {
    device(ctx, api, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    put(ctx, api, out.get(), &word.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IPropertyStore::GetValue。
///
/// # 契約
/// - 拒む: 名前の項目でないポインタ、読めないか測っていない項目 ([`Property::of`])、書けない出力先なら `End`
/// - 後: 名前の新しい文字列を VT_LPWSTR の PROPVARIANT に書いて (他の欄は 0) S_OK。最後のエラーは [`Property::error`] @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_value(ctx: &mut Ctx<'_, '_, Winmm>, (this, key, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::GetValue";
    if !matches!(thing(ctx, API, this.0)?, (_, Thing::Store)) {
        return Err(unsupported(API, WinmmCase::AudioNotObject));
    }
    let mut set = [0u8; 16];
    let mut number = [0u8; 4];
    for (at, bytes) in [(key, &mut set[..]), (key.wrapping_add(16), &mut number[..])] {
        abi::read_into(ctx.process(), ctx.env(), at, bytes).or_unsupported(API, WinmmCase::UnreadableAudioArgument)?;
    }
    let property = Property::of(&set, u32::from_le_bytes(number)).ok_or(unsupported(API, WinmmCase::AudioProperty))?;
    let text = string(ctx, API, property.text())?;
    let value: Vec<u8> = [VT_LPWSTR, 0, text, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    put(ctx, API, out.get(), &value)?;
    if let Some(error) = property.error() {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(S_OK))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{E_INVALIDARG, E_NOTFOUND, ID, Property, named};
    use crate::win::cases::WinmmCase;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// 番号の文字列は、自分のものだけが終端を指す。
    #[test]
    fn only_the_own_id_names_an_endpoint() {
        assert_eq!(named(&units(ID), true), Ok(0));
        assert_eq!(named(&units(ID), false), Ok(E_NOTFOUND));
        assert_eq!(named(&units(&ID.replace("73616b65", "73616b66")), true), Ok(E_NOTFOUND));
        assert_eq!(named(&units("nobody"), true), Ok(E_INVALIDARG));
        assert_eq!(named(&units("{0.0.0}"), true), Err(WinmmCase::AudioEndpointName));
        assert_eq!(ID.len(), 0x37);
    }

    /// 全体の名前は、終端の説明の後に括弧の中の装置の名前。
    #[test]
    fn the_full_name_joins_the_description_and_the_adapter() {
        assert_eq!(Property::FullName.text(), format!("{} ({})", Property::Description.text(), Property::Adapter.text()));
    }
}
