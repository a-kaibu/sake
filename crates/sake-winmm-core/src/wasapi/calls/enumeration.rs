//! IMMDeviceEnumerator・IMMDeviceCollection・IMMDevice・IMMEndpoint・IPropertyStore の方法。区画とヒープは呼ぶ側に頼む。

use sake_save::Save;
use sake_winapi::args::{AccessMask, ComObject, Flags, Index, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::values::{ACTIVE, Asked, E_NOTFOUND, ID, Listing, Property, listed, named};
use super::{AudioCase, E_INVALIDARG, E_NOINTERFACE, E_POINTER, Endpoints, S_OK, Wanting, put, refused, thing};
use crate::wasapi::objects::{Thing, Wanted};

/// 番号の文字列を読む上限 (UTF-16 の単位)。
const NAME_LIMIT: usize = 256;
/// eRender。
const RENDER: u32 = 0;
/// eAll。
const BOTH: u32 = 2;
/// VT_LPWSTR。
const VT_LPWSTR: u32 = 31;

/// 頼みの後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pending {
    /// 作った区画を `thing` にして出力先に書く。
    Hand {
        /// 物の種類。
        thing: Thing,
        /// 出力先。
        out: u32,
        /// IMMDevice::Activate (最後のエラーが ERROR_SXS_KEY_NOT_FOUND)。
        activated: bool,
    },
    /// 作った終端を持つ集まりを作る。
    Collect {
        /// 出力先。
        out: u32,
    },
    /// 作った名前の項目を終端に持たせる。
    Store {
        /// 終端の主なポインタ。
        main: u32,
        /// 使い方。
        access: u32,
        /// 出力先。
        out: u32,
    },
    /// 作った文字列の番地を出力先に書く。
    Id {
        /// 出力先。
        out: u32,
    },
    /// 作った文字列の番地を PROPVARIANT に書く。
    Value {
        /// 出力先。
        out: u32,
        /// 読んだ後の最後のエラーを 0 にするか。
        clears: bool,
    },
}

/// 終端 `this` の主なポインタと、使い方ごとに開いた名前の項目。
fn device(state: &Endpoints<'_>, this: u32) -> Result<(u32, [Option<u32>; 3]), Halt> {
    match thing(state.audio, this)? {
        (main, Thing::Device(store)) => Ok((main, store)),
        _ => Err(Halt::Refused(AudioCase::NotObject.into())),
    }
}

/// `this` が終端を列挙する物かを確かめる。
fn enumerator(state: &Endpoints<'_>, this: u32) -> Result<(), Halt> {
    match thing(state.audio, this)? {
        (_, Thing::Enumerator) => Ok(()),
        _ => Err(Halt::Refused(AudioCase::NotObject.into())),
    }
}

/// 終端の集まり `this` の終端。
fn collection(state: &Endpoints<'_>, this: u32) -> Result<Option<u32>, Halt> {
    match thing(state.audio, this)? {
        (_, Thing::Collection(device)) => Ok(device),
        _ => Err(Halt::Refused(AudioCase::NotObject.into())),
    }
}

/// 参照 1 の新しい `thing` を作って `out` に書くことを頼む。
const fn hand_out(thing: Thing, out: Va) -> Step<Wanting, Pending> {
    Step::Ask(Wanting::Make(thing), Pending::Hand { thing, out: out.get(), activated: false })
}

/// 続き `next` を、区画か文字列の番地 `address` で進める。
///
/// # 契約
/// - 後: 出力先に書くか、次の区画を頼む @test(prop_things_are_handed_out)
///
/// # Errors
///
/// 書けない出力先と表に無い物。
pub fn resumed(mut state: Endpoints<'_>, next: Pending, address: u32) -> Result<Step<Wanting, Pending>, Halt> {
    match next {
        Pending::Hand { thing, out, activated } => {
            state.audio.things.insert(address, thing);
            put(&mut state.guest, Va::new(out), &address.to_le_bytes())?;
            Ok(Step::Done(if activated { Answer::fail(WinError::SXS_KEY_NOT_FOUND, S_OK) } else { Answer::new(S_OK) }))
        }
        Pending::Collect { out } => {
            state.audio.things.insert(address, Thing::Device([None; 3]));
            Ok(hand_out(Thing::Collection(Some(address)), Va::new(out)))
        }
        Pending::Store { main, access, out } => {
            state.audio.things.insert(address, Thing::Store);
            let (_, mut held) = device(&state, main)?;
            if let Some(kept) = usize::try_from(access).ok().and_then(|access| held.get_mut(access)) {
                *kept = Some(address);
            }
            state.audio.things.put(main, Thing::Device(held))?;
            state.audio.things.add(address)?;
            put(&mut state.guest, Va::new(out), &address.to_le_bytes())?;
            Ok(Step::Done(Answer::new(S_OK)))
        }
        Pending::Id { out } => {
            put(&mut state.guest, Va::new(out), &address.to_le_bytes())?;
            Ok(Step::Done(Answer::new(S_OK)))
        }
        Pending::Value { out, clears } => {
            let value: Vec<u8> = [VT_LPWSTR, 0, address, 0].into_iter().flat_map(u32::to_le_bytes).collect();
            put(&mut state.guest, Va::new(out), &value)?;
            Ok(Step::Done(if clears { Answer::fail(WinError::SUCCESS, S_OK) } else { Answer::new(S_OK) }))
        }
    }
}

/// [`resumed`] で進める方法を一つ作る。
macro_rules! operation {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Endpoints<'a>;
            type Ask = Wanting;
            type Next = Pending;

            fn start(state: Endpoints<'_>, args: $args) -> Result<Step<Wanting, Pending>, Halt> {
                $start(state, args)
            }

            fn resume(state: Endpoints<'_>, next: Pending, address: u32) -> Result<Step<Wanting, Pending>, Halt> {
                resumed(state, next, address)
            }
        }
    };
}

operation!(
    /// IMMDeviceEnumerator::EnumAudioEndpoints。
    EnumAudioEndpoints, (ComObject, ValueType, ValueType, Va), enum_audio_endpoints
);
operation!(
    /// IMMDeviceEnumerator::GetDefaultAudioEndpoint。
    GetDefaultAudioEndpoint, (ComObject, ValueType, ValueType, Va), get_default_audio_endpoint
);
operation!(
    /// IMMDeviceEnumerator::GetDevice。
    GetDevice, (ComObject, Va, Va), get_device
);
operation!(
    /// IMMDevice::Activate。
    Activate, (ComObject, Va, Flags, Va, Va), activate
);
operation!(
    /// IMMDevice::OpenPropertyStore。
    OpenPropertyStore, (ComObject, AccessMask, Va), open_property_store
);
operation!(
    /// IMMDevice::GetId。
    GetId, (ComObject, Va), get_id
);
operation!(
    /// IMMDevice::GetState。
    GetState, (ComObject, Va), get_state
);
operation!(
    /// IMMEndpoint::GetDataFlow。
    GetDataFlow, (ComObject, Va), get_data_flow
);
operation!(
    /// IPropertyStore::GetValue。
    GetValue, (ComObject, Va, Va), get_value
);
operation!(
    /// IMMDeviceCollection::GetCount。
    GetCount, (ComObject, Va), get_count
);
operation!(
    /// IMMDeviceCollection::Item。
    Item, (ComObject, Index, Va), item
);

const fn done(value: u32) -> Step<Wanting, Pending> {
    Step::Done(Answer::new(value))
}

fn enum_audio_endpoints(mut state: Endpoints<'_>, (this, flow, states, out): (ComObject, ValueType, ValueType, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    enumerator(&state, this.0)?;
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    let speakers = match listed(Listing { flow: flow.0, states: states.0 }).map_err(|case| Halt::Refused(case.into()))? {
        Asked::Refused => return Ok(done(refused(&mut state.guest, out, E_INVALIDARG)?)),
        Asked::Microphones => false,
        Asked::Speakers => state.speakers,
    };
    Ok(if speakers { Step::Ask(Wanting::Make(Thing::Device([None; 3])), Pending::Collect { out: out.get() }) } else { hand_out(Thing::Collection(None), out) })
}

fn get_default_audio_endpoint(mut state: Endpoints<'_>, (this, flow, role, out): (ComObject, ValueType, ValueType, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    enumerator(&state, this.0)?;
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    if role.0 >= 3 {
        return Ok(done(E_INVALIDARG));
    }
    if flow.0 >= BOTH {
        return Ok(done(refused(&mut state.guest, out, E_INVALIDARG)?));
    }
    if flow.0 != RENDER || !state.speakers {
        return Ok(done(refused(&mut state.guest, out, E_NOTFOUND)?));
    }
    Ok(hand_out(Thing::Device([None; 3]), out))
}

fn get_device(mut state: Endpoints<'_>, (this, id, out): (ComObject, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    enumerator(&state, this.0)?;
    if id.get() == 0 {
        return Ok(done(refused(&mut state.guest, out, E_POINTER)?));
    }
    let units = refuse_fault(state.guest.wide_string(id, NAME_LIMIT), AudioCase::UnreadableArgument)?.ok_or(Halt::Refused(AudioCase::UnreadableArgument.into()))?;
    match named(&units, state.speakers).map_err(|case| Halt::Refused(case.into()))? {
        S_OK => Ok(hand_out(Thing::Device([None; 3]), out)),
        answer => Ok(done(refused(&mut state.guest, out, answer)?)),
    }
}

fn activate(mut state: Endpoints<'_>, (this, iid, context, parameters, out): (ComObject, Va, Flags, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    device(&state, this.0)?;
    if !matches!(context.0, 1 | 4 | 0x17) || parameters.get() != 0 {
        return Err(Halt::Refused(AudioCase::Activation.into()));
    }
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    let bytes = refuse_fault(state.guest.read::<16>(iid), AudioCase::UnreadableArgument)?;
    match Wanted::of(&bytes).ok_or(Halt::Refused(AudioCase::Interface.into()))? {
        Wanted::Client => {}
        Wanted::Unknown | Wanted::Render => return Ok(done(refused(&mut state.guest, out, E_NOINTERFACE)?)),
        Wanted::Enumerator | Wanted::Collection | Wanted::Device | Wanted::Endpoint | Wanted::Store | Wanted::Capture => {
            return Err(Halt::Refused(AudioCase::Interface.into()));
        }
    }
    Ok(Step::Ask(Wanting::Make(Thing::Client), Pending::Hand { thing: Thing::Client, out: out.get(), activated: true }))
}

fn open_property_store(mut state: Endpoints<'_>, (this, access, out): (ComObject, AccessMask, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let (main, held) = device(&state, this.0)?;
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    let Some(known) = usize::try_from(access.0).ok().and_then(|access| held.get(access).copied()) else {
        return Ok(done(refused(&mut state.guest, out, E_INVALIDARG)?));
    };
    let Some(store) = known else { return Ok(Step::Ask(Wanting::Make(Thing::Store), Pending::Store { main, access: access.0, out: out.get() })) };
    state.audio.things.add(store)?;
    put(&mut state.guest, out, &store.to_le_bytes())?;
    Ok(done(S_OK))
}

fn get_id(state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    device(&state, this.0)?;
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    Ok(Step::Ask(Wanting::Text { bytes: ID.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(), value: false }, Pending::Id { out: out.get() }))
}

/// 終端 `this` の変わらない語 `word` を `out` へ書く。
fn told(mut state: Endpoints<'_>, (this, out): (ComObject, Va), word: u32) -> Result<Step<Wanting, Pending>, Halt> {
    device(&state, this.0)?;
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    put(&mut state.guest, out, &word.to_le_bytes())?;
    Ok(done(S_OK))
}

fn get_state(state: Endpoints<'_>, args: (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    told(state, args, ACTIVE)
}

fn get_data_flow(state: Endpoints<'_>, args: (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    told(state, args, RENDER)
}

fn get_value(mut state: Endpoints<'_>, (this, key, out): (ComObject, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    if !matches!(thing(state.audio, this.0)?, (_, Thing::Store)) {
        return Err(Halt::Refused(AudioCase::NotObject.into()));
    }
    let set = refuse_fault(state.guest.read::<16>(key), AudioCase::UnreadableArgument)?;
    let number = refuse_fault(state.guest.read::<4>(key.wrapping_add(16)), AudioCase::UnreadableArgument)?;
    let property = Property::of(&set, u32::from_le_bytes(number)).ok_or(Halt::Refused(AudioCase::Property.into()))?;
    Ok(Step::Ask(Wanting::Text { bytes: property.text().encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(), value: true }, Pending::Value { out: out.get(), clears: property.error().is_some() }))
}

fn get_count(mut state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let count = u32::from(collection(&state, this.0)?.is_some());
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    put(&mut state.guest, out, &count.to_le_bytes())?;
    Ok(done(S_OK))
}

fn item(mut state: Endpoints<'_>, (this, number, out): (ComObject, Index, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let held = collection(&state, this.0)?;
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    match held {
        Some(device) if number.0 == 0 => {
            state.audio.things.add(device)?;
            put(&mut state.guest, out, &device.to_le_bytes())?;
            Ok(done(S_OK))
        }
        _ => Ok(done(refused(&mut state.guest, out, E_INVALIDARG)?)),
    }
}
