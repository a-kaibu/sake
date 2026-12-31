//! 開いているものの表とゲストのメモリだけで答える関数。

use sake_winapi::args::{AcmHandle, Flags};
use sake_winapi::portable::HandleOut;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::answers::{INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR};
use crate::builtin::VERSION;
use crate::cases::Msacm32Case;
use crate::host::Object;
use crate::state::handles::Handles;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// ハンドルを書き出す関数が借りる状態。
pub struct Naming<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 開いたものと足したもの。
    pub handles: &'a Handles,
}

/// acmGetVersion。
///
/// # 契約
/// - 後: 5.0 (0x05000000)。最後のエラーは変えない @test(sake::guests dxsound::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn get_version(_handles: &mut Handles, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(VERSION))
}

/// 流れが開いているか (`standing`) と、旗 `flags` だけで決まる答え。
///
/// # 契約
/// - 後: 開いていなければ旗によらず MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、他は MMSYSERR_NOERROR @kani(acm_stream_flags) @test(sake::guests acmedge::the_default_host_matches_windows)
#[must_use]
pub const fn plain(standing: bool, flags: u32) -> u32 {
    if !standing {
        INVALHANDLE
    } else if flags == 0 {
        NOERROR
    } else {
        INVALFLAG
    }
}

/// acmStreamReset。同期の流れには待っている変換が無いので、状態は変わらない。
///
/// # 契約
/// - 後: [`plain`] の答え @test(prop_the_handle_calls_answer_by_the_table) @test(sake::guests acmstream::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub fn stream_reset(handles: &mut Handles, (handle, flags): (AcmHandle, Flags)) -> Result<Answer, Halt> {
    Ok(Answer::new(plain(handles.streaming(handle.0), flags.0)))
}

/// acmDriverID。
///
/// # 契約
/// - 後: 知らないハンドルは MMSYSERR_INVALHANDLE、出力先が NULL なら MMSYSERR_INVALPARAM、0 でない旗は MMSYSERR_INVALFLAG。他は駆動部の HACMDRIVERID を書いて MMSYSERR_NOERROR。最後のエラーは変えない @test(prop_the_handle_calls_answer_by_the_table) @test(sake::guests acmadmin::the_default_host_matches_windows)
///
/// # Errors
///
/// 書けない出力先は、扱わない使い方。
pub fn driver_id(mut view: Naming<'_>, (object, out, flags): (AcmHandle, HandleOut, Flags)) -> Result<Answer, Halt> {
    let handles = view.handles;
    let Some(id) = handles.own_id(object.0).or_else(|| handles.behind(object.0).and_then(|place| Object::Driver.handle(place.0))) else {
        return Ok(Answer::new(INVALHANDLE));
    };
    if out.at().get() == 0 {
        return Ok(Answer::new(INVALPARAM));
    }
    if flags.0 != 0 {
        return Ok(Answer::new(INVALFLAG));
    }
    refuse_fault(view.guest.write(out.at(), &out.encoded(id)), Msacm32Case::UnwritableOut)?;
    Ok(Answer::new(NOERROR))
}
