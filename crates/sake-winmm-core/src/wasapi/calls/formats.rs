//! IAudioClient の形式と周期の問い合わせ (用意の前にも答える方法)。

use sake_winapi::args::{ComObject, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};
use sake_winapi::word::Word;

use super::enumeration::done;
use super::pending::{operation, Pending, resumed};
use super::{AudioCase, Block, E_INVALIDARG, E_POINTER, Endpoints, S_OK, Wanting, give, put, refused, thing};
use crate::wasapi::format::{EXTRA_LEN, PLAIN_LEN, Shape, Verdict, mix};
use crate::wasapi::objects::Thing;

/// S_FALSE。
pub(super) const S_FALSE: u32 = 1;
/// AUDCLNT_E_UNSUPPORTED_FORMAT。
pub(super) const UNSUPPORTED_FORMAT: u32 = 0x8889_0008;
/// AUDCLNT_SHAREMODE_SHARED。
const SHARED: u32 = 0;
/// AUDCLNT_SHAREMODE_EXCLUSIVE。
pub(super) const EXCLUSIVE: u32 = 1;
/// 装置の周期 (100 ナノ秒の数)。
const PERIOD: u64 = 100_000;

operation!(
    /// IAudioClient::IsFormatSupported。
    IsFormatSupported, (ComObject, ValueType, Va, WordOut), is_format_supported
);
operation!(
    /// IAudioClient::GetMixFormat。
    GetMixFormat, (ComObject, WordOut), get_mix_format
);
operation!(
    /// IAudioClient::GetDevicePeriod。
    GetDevicePeriod, (ComObject, Va, Va), get_device_period
);

/// クライアント `this` の主なポインタ。
pub(super) fn client(state: &Endpoints<'_>, this: u32) -> Result<u32, Halt> {
    match thing(state.audio, this)? {
        (main, Thing::Client) => Ok(main),
        _ => Err(Halt::Refused(AudioCase::NotObject.into())),
    }
}

/// 番地 `at` の形式。
///
/// # 契約
/// - 後: 読んだ欄。cbSize が [`EXTRA_LEN`] 以上なら後ろの欄も読む @test(prop_the_formats_are_judged)
///
/// # Errors
///
/// 読めない形式と、測っていない形の形式は [`Halt::Refused`]。
pub fn read_format(guest: &mut Guest<'_>, at: Va) -> Result<Shape, Halt> {
    let mut plain = [0u8; PLAIN_LEN];
    refuse_fault(guest.read_into(at, &mut plain), AudioCase::UnreadableArgument)?;
    let [.., low, high] = plain;
    let mut extra = [0u8; 22];
    let extended = u16::from_le_bytes([low, high]) >= EXTRA_LEN;
    if extended {
        refuse_fault(guest.read_into(at.wrapping_add(18), &mut extra), AudioCase::UnreadableArgument)?;
    }
    Shape::read(&plain, extended.then_some(&extra)).ok_or(Halt::Refused(AudioCase::Format.into()))
}

/// 欄の食い違う形式への IsFormatSupported の答え (Windows 実機 guest/wasapiclient.golden・guest/x64wasapiclient.golden)。
///
/// # 契約
/// - 後: 32 ビットは E_INVALIDARG、x64 は AUDCLNT_E_UNSUPPORTED_FORMAT @test(a_broken_format_is_answered_by_width)
const fn broken_answer(width: Word) -> u32 {
    match width {
        Word::Narrow => E_INVALIDARG,
        Word::Wide => UNSUPPORTED_FORMAT,
    }
}

fn is_format_supported(mut state: Endpoints<'_>, (this, mode, format, closest): (ComObject, ValueType, Va, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
    client(&state, this.0)?;
    if closest.at().get() == 0 {
        return Ok(done(E_POINTER));
    }
    if format.get() == 0 {
        return Ok(done(refused(&mut state.guest, closest, E_POINTER)?));
    }
    match mode.0 {
        SHARED => {}
        EXCLUSIVE => return Err(Halt::Refused(AudioCase::Exclusive.into())),
        _ => return Ok(done(refused(&mut state.guest, closest, UNSUPPORTED_FORMAT)?)),
    }
    match read_format(&mut state.guest, format)?.verdict().map_err(|_| Halt::Refused(AudioCase::Format.into()))? {
        Verdict::Accepted(_) => Ok(done(refused(&mut state.guest, closest, S_OK)?)),
        Verdict::Broken => Ok(done(refused(&mut state.guest, closest, broken_answer(closest.width()))?)),
        Verdict::Different => Ok(Step::Ask(Wanting::Block { bytes: mix(), of: Block::Closest }, Pending::Closest { out: closest })),
    }
}

fn get_mix_format(state: Endpoints<'_>, (this, out): (ComObject, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
    client(&state, this.0)?;
    if out.at().get() == 0 {
        return Ok(done(E_POINTER));
    }
    Ok(Step::Ask(Wanting::Block { bytes: mix(), of: Block::Mix }, Pending::Mix { out }))
}

/// 混ぜる形式の写しの番地 `address` を `out` へ書く。プロセスで初めの問い合わせなら最後のエラーは 0。
pub(super) fn mixed(mut state: Endpoints<'_>, out: WordOut, address: u32) -> Result<Step<Wanting, Pending>, Halt> {
    give(&mut state.guest, out, address)?;
    Ok(Step::Done(if core::mem::replace(&mut state.audio.mixed, true) { Answer::new(S_OK) } else { Answer::fail(WinError::SUCCESS, S_OK) }))
}

fn get_device_period(mut state: Endpoints<'_>, (this, usual, least): (ComObject, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    client(&state, this.0)?;
    if usual.get() == 0 && least.get() == 0 {
        return Ok(done(E_POINTER));
    }
    for out in [usual, least] {
        if out.get() != 0 {
            put(&mut state.guest, out, &PERIOD.to_le_bytes())?;
        }
    }
    Ok(done(S_OK))
}

#[cfg(test)]
mod tests;
