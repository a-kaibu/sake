//! IMMDevice・IMMEndpoint・IPropertyStore の方法 (終端の名前と状態)。

use sake_winapi::args::{AccessMask, ComObject};
use sake_winapi::guest::Va;
use sake_winapi::portable::{PropVariantAt, WordOut};
use sake_winapi::step::{Halt, Operation, Step, refuse_fault};

use super::enumeration::{device, done};
use super::pending::{operation, Pending, resumed};
use super::values::{ACTIVE, ID, Property};
use super::{AudioCase, Block, E_INVALIDARG, E_POINTER, Endpoints, S_OK, Wanting, give, put, refused, thing};
use crate::wasapi::objects::Thing;

/// eRender。
const RENDER: u32 = 0;

operation!(
    /// IMMDevice::OpenPropertyStore。
    OpenPropertyStore, (ComObject, AccessMask, WordOut), open_property_store
);
operation!(
    /// IMMDevice::GetId。
    GetId, (ComObject, WordOut), get_id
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
    GetValue, (ComObject, Va, PropVariantAt), get_value
);

fn open_property_store(mut state: Endpoints<'_>, (this, access, out): (ComObject, AccessMask, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
    let (main, held) = device(&state, this.0)?;
    if out.at().get() == 0 {
        return Ok(done(E_POINTER));
    }
    let Some(known) = usize::try_from(access.0).ok().and_then(|access| held.get(access).copied()) else {
        return Ok(done(refused(&mut state.guest, out, E_INVALIDARG)?));
    };
    let Some(store) = known else { return Ok(Step::Ask(Wanting::Make(Thing::Store), Pending::Store { main, access: access.0, out })) };
    state.audio.things.add(store)?;
    give(&mut state.guest, out, store)?;
    Ok(done(S_OK))
}

fn get_id(state: Endpoints<'_>, (this, out): (ComObject, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
    device(&state, this.0)?;
    if out.at().get() == 0 {
        return Ok(done(E_POINTER));
    }
    Ok(Step::Ask(Wanting::Block { bytes: ID.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(), of: Block::Id }, Pending::Id { out }))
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

fn get_value(mut state: Endpoints<'_>, (this, key, out): (ComObject, Va, PropVariantAt)) -> Result<Step<Wanting, Pending>, Halt> {
    if !matches!(thing(state.audio, this.0)?, (_, Thing::Store)) {
        return Err(Halt::Refused(AudioCase::NotObject.into()));
    }
    let set = refuse_fault(state.guest.read::<16>(key), AudioCase::UnreadableArgument)?;
    let number = refuse_fault(state.guest.read::<4>(key.wrapping_add(16)), AudioCase::UnreadableArgument)?;
    let property = Property::of(&set, u32::from_le_bytes(number)).ok_or(Halt::Refused(AudioCase::Property.into()))?;
    Ok(Step::Ask(Wanting::Block { bytes: property.text().encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(), of: Block::Value }, Pending::Value { out, clears: property.error().is_some() }))
}
