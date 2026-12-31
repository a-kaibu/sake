//! DirectSoundEnumerateA — 装置を順に呼び返しへ渡す。0 が返れば終える。

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::portable::CodeAt;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{ENUM_DEVICES, EnumDevice};
use crate::device::Devices;
use crate::result::{DS_OK, E_INVALIDARG};

/// 呼び返しの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Listing {
    /// 呼び返し。
    pub callback: Va,
    /// 呼び返しへ渡す値。
    pub context: Va,
    /// 次に渡す装置の位置。
    pub next: u32,
}

/// 終端の 0 を足したバイト列。
fn nulstr(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out.push(0);
    out
}

/// 呼び返しに渡す、音の出力装置 `device` の引数。
fn device_args(device: &EnumDevice, context: Va) -> Vec<Argument> {
    let guid = match device.guid {
        Some(bytes) => Argument::Block(bytes.to_vec()),
        None => Argument::Value(0),
    };
    vec![guid, Argument::Block(nulstr(device.desc)), Argument::Block(nulstr(device.module)), Argument::Value(context.get())]
}

/// 位置 `next` の装置を呼び返しへ渡す。尽きれば DS_OK。
///
/// # 契約
/// - 後: 装置があればその引数の呼び返し、尽きれば DS_OK @test(prop_every_device_is_offered_until_the_callback_stops)
fn offer(listing: Listing) -> Step<Invoke, Listing> {
    let found = usize::try_from(listing.next).ok().and_then(|at| ENUM_DEVICES.get(at));
    match found {
        Some(device) => Step::Ask(Invoke { target: listing.callback.get(), args: device_args(device, listing.context) }, Listing { next: listing.next.saturating_add(1), ..listing }),
        None => Step::Done(Answer::new(DS_OK)),
    }
}

/// `DirectSoundEnumerateA`。
///
/// # 契約
/// - 後: callback が NULL なら E_INVALIDARG。他は実機の装置を順に渡し、0 が返るか尽きれば DS_OK @test(prop_every_device_is_offered_until_the_callback_stops) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub struct Enumerate;

impl Operation for Enumerate {
    type Args = (CodeAt, Va);
    type State<'a> = Devices<'a>;
    type Ask = Invoke;
    type Next = Listing;

    fn start(_: Devices<'_>, (callback, context): Self::Args) -> Result<Step<Invoke, Listing>, Halt> {
        let callback = callback.at();
        if callback.get() == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        Ok(offer(Listing { callback, context, next: 0 }))
    }

    fn resume(_: Devices<'_>, next: Listing, returned: Returned) -> Result<Step<Invoke, Listing>, Halt> {
        if returned.value == 0 {
            return Ok(Step::Done(Answer::new(DS_OK)));
        }
        Ok(offer(next))
    }
}

#[cfg(test)]
mod tests;
