//! IMMDeviceEnumerator・IMMDeviceCollection・IMMDevice・IMMEndpoint・IPropertyStore の方法。区画とヒープは呼ぶ側に頼む。

use sake_winapi::args::{ComObject, Flags, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::pending::{Pending, operation, resumed};
use super::values::{Asked, E_NOTFOUND, Listing, listed, named};
use super::{AudioCase, E_INVALIDARG, E_NOINTERFACE, E_POINTER, Endpoints, S_OK, Wanting, give, put, refused, thing};
use crate::wasapi::objects::{Thing, Wanted};

/// 番号の文字列を読む上限 (UTF-16 の単位)。
const NAME_LIMIT: usize = 256;
/// eRender。
const RENDER: u32 = 0;
/// eAll。
const BOTH: u32 = 2;

/// 終端 `this` の主なポインタと、使い方ごとに開いた名前の項目。
pub(super) fn device(state: &Endpoints<'_>, this: u32) -> Result<(u32, [Option<u32>; 3]), Halt> {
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
pub(super) const fn hand_out(thing: Thing, out: WordOut) -> Step<Wanting, Pending> {
    Step::Ask(Wanting::Make(thing), Pending::Hand { thing, out, activated: false })
}

operation!(
    /// IMMDeviceEnumerator::EnumAudioEndpoints。
    EnumAudioEndpoints, (ComObject, ValueType, ValueType, WordOut), enum_audio_endpoints
);
operation!(
    /// IMMDeviceEnumerator::GetDefaultAudioEndpoint。
    GetDefaultAudioEndpoint, (ComObject, ValueType, ValueType, WordOut), get_default_audio_endpoint
);
operation!(
    /// IMMDeviceEnumerator::GetDevice。
    GetDevice, (ComObject, Va, WordOut), get_device
);
operation!(
    /// IMMDevice::Activate。
    Activate, (ComObject, Va, Flags, Va, WordOut), activate
);
operation!(
    /// IMMDeviceCollection::GetCount。
    GetCount, (ComObject, Va), get_count
);
operation!(
    /// IMMDeviceCollection::Item。
    Item, (ComObject, Index, WordOut), item
);

pub(super) const fn done(value: u32) -> Step<Wanting, Pending> {
    Step::Done(Answer::new(value))
}

fn enum_audio_endpoints(mut state: Endpoints<'_>, (this, flow, states, out): (ComObject, ValueType, ValueType, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
    enumerator(&state, this.0)?;
    if out.at().get() == 0 {
        return Ok(done(E_POINTER));
    }
    let speakers = match listed(Listing { flow: flow.0, states: states.0 }).map_err(|case| Halt::Refused(case.into()))? {
        Asked::Refused => return Ok(done(refused(&mut state.guest, out, E_INVALIDARG)?)),
        Asked::Microphones => false,
        Asked::Speakers => state.speakers,
    };
    Ok(if speakers { Step::Ask(Wanting::Make(Thing::Device([None; 3])), Pending::Collect { out }) } else { hand_out(Thing::Collection(None), out) })
}

fn get_default_audio_endpoint(mut state: Endpoints<'_>, (this, flow, role, out): (ComObject, ValueType, ValueType, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
    enumerator(&state, this.0)?;
    if out.at().get() == 0 {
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

fn get_device(mut state: Endpoints<'_>, (this, id, out): (ComObject, Va, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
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

fn activate(mut state: Endpoints<'_>, (this, iid, context, parameters, out): (ComObject, Va, Flags, Va, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
    device(&state, this.0)?;
    if !matches!(context.0, 1 | 4 | 0x17) || parameters.get() != 0 {
        return Err(Halt::Refused(AudioCase::Activation.into()));
    }
    if out.at().get() == 0 {
        return Ok(done(E_POINTER));
    }
    let bytes = refuse_fault(state.guest.read::<16>(iid), AudioCase::UnreadableArgument)?;
    match Wanted::of(&bytes).ok_or(Halt::Refused(AudioCase::Interface.into()))? {
        Wanted::Client | Wanted::Client2 | Wanted::Client3 => {}
        Wanted::Volume => return Ok(Step::Ask(Wanting::Make(Thing::Volume), Pending::Hand { thing: Thing::Volume, out, activated: true })),
        Wanted::Unknown | Wanted::Render => return Ok(done(refused(&mut state.guest, out, E_NOINTERFACE)?)),
        Wanted::Enumerator | Wanted::Collection | Wanted::Device | Wanted::Endpoint | Wanted::Store | Wanted::Capture | Wanted::Clock | Wanted::Clock2 | Wanted::Simple | Wanted::Levels | Wanted::VolumeEx => {
            return Err(Halt::Refused(AudioCase::Interface.into()));
        }
    }
    Ok(Step::Ask(Wanting::Make(Thing::Client), Pending::Hand { thing: Thing::Client, out, activated: true }))
}

fn get_count(mut state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let count = u32::from(collection(&state, this.0)?.is_some());
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    put(&mut state.guest, out, &count.to_le_bytes())?;
    Ok(done(S_OK))
}

fn item(mut state: Endpoints<'_>, (this, number, out): (ComObject, Index, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
    let held = collection(&state, this.0)?;
    if out.at().get() == 0 {
        return Ok(done(E_POINTER));
    }
    match held {
        Some(device) if number.0 == 0 => {
            state.audio.things.add(device)?;
            give(&mut state.guest, out, device)?;
            Ok(done(S_OK))
        }
        _ => Ok(done(refused(&mut state.guest, out, E_INVALIDARG)?)),
    }
}
