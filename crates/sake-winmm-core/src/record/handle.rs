//! 開いた録音の装置を渡す関数。装置は開けないので、どのハンドルも開いた装置でない。

use sake_winapi::args::{Flags, Handle};
use sake_winapi::guest::Va;
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Halt};

use super::{BADDEVICEID, INVALHANDLE, INVALPARAM};

/// `waveInClose`・`Start`・`Stop`・`Reset` と `midiInClose`・`Start`・`Stop`・`Reset`。
///
/// # 契約
/// - 後: MMSYSERR_INVALHANDLE @test(prop_no_handle_is_an_open_input)
///
/// # Errors
///
/// 止まらない。
pub const fn closed_input((): (), (_handle,): (Handle,)) -> Result<Answer, Halt> {
    Ok(Answer::new(INVALHANDLE))
}

/// `waveInGetID(ハンドル, 番号の出力先)`。
///
/// # 契約
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM、他は MMSYSERR_INVALHANDLE で何も書かない @test(prop_no_handle_is_an_open_input)
///
/// # Errors
///
/// 止まらない。
pub const fn wave_in_get_id((): (), (_handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(if out.get() == 0 { INVALPARAM } else { INVALHANDLE }))
}

/// `midiInGetID(ハンドル, 番号の出力先)`。
///
/// # 契約
/// - 後: MMSYSERR_INVALHANDLE で何も書かない @test(prop_no_handle_is_an_open_input)
///
/// # Errors
///
/// 止まらない。
pub const fn midi_in_get_id((): (), (_handle, _out): (Handle, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(INVALHANDLE))
}

/// `waveInGetPosition(ハンドル, MMTIME, 大きさ)`。
///
/// # 契約
/// - 後: MMTIME が NULL なら MMSYSERR_INVALPARAM、他は MMSYSERR_INVALHANDLE @test(prop_no_handle_is_an_open_input)
///
/// # Errors
///
/// 止まらない。
pub const fn wave_in_get_position((): (), (_handle, time, _size): (Handle, Va, Flags)) -> Result<Answer, Halt> {
    Ok(Answer::new(if time.get() == 0 { INVALPARAM } else { INVALHANDLE }))
}

/// `waveInMessage` と `midiInMessage`。
///
/// # 契約
/// - 後: どの知らせも MMSYSERR_BADDEVICEID @test(prop_no_handle_is_an_open_input)
///
/// # Errors
///
/// 止まらない。
pub const fn input_message((): (), (_handle, _message, _first, _second): (Handle, Flags, SizeT, SizeT)) -> Result<Answer, Halt> {
    Ok(Answer::new(BADDEVICEID))
}
