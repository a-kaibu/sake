//! waveOutMessage が答える知らせ。

use sake_winapi::args::{MessageNumber, WaveOut};
use sake_winapi::portable::SizeT;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{MMSYSERR_BADDEVICEID, MMSYSERR_NODRIVER, MMSYSERR_NOTSUPPORTED, Named, Opening, WaveInfoCase, Waving};
use crate::wave::open::Route;

/// waveOutMessage のメッセージの番号のうち、Windows 実機で測ったもの (駆動の側の WODM_* と DRV_*)。
const WODM_INIT: u32 = 0;
const WODM_GETNUMDEVS: u32 = 3;
const WODM_GETDEVCAPS: u32 = 4;
const WODM_OPEN: u32 = 5;
const WODM_GETVOLUME: u32 = 0x10;
const WODM_BUSY: u32 = 0x15;
const WODM_LAST: u32 = 0x17;
const DRV_QUERYDEVICEINTERFACESIZE: u32 = 0x80D;
const DRV_QUERYMAPID: u32 = 0x815;
const DRV_USER: u32 = 0x4000;
const DRV_END: u32 = 0xFFFF;
/// 番号 0 の装置への WODM_GETNUMDEVS の答え。
const DRIVER_DEVICES: u32 = 0x0006_0000;
/// WAVE_MAPPER で開いた装置への WODM_GETNUMDEVS の答え。
const MAPPER_DEVICES: u32 = 1;
/// 仮想の装置の装置の道筋の大きさ (バイト)。
const INTERFACE_SIZE: u32 = 0x80;

/// 駆動の側のメッセージの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Told {
    /// この値を返すだけ。
    Value(u32),
    /// 音量を一つ目の引数の指す先へ書く。
    Volume,
    /// 装置の名前の大きさを一つ目の引数の指す先へ書く。
    NameLen,
}

/// メッセージ `message` の答え。
///
/// # 契約
/// - 拒む: Windows 実機で測っていないメッセージなら `None`
/// - 後: 番号 3 は 0x60000 (WAVE_MAPPER で開いた HWAVEOUT は 1)、4 と 5 は MMSYSERR_NODRIVER、音量は HWAVEOUT だけが答え (番号なら MMSYSERR_NODRIVER)、装置の道筋の大きさは番号 0 だけが答える。他は MMSYSERR_NOTSUPPORTED @kani(wave_messages)
pub(super) const fn told(named: Named, message: u32) -> Option<Told> {
    match (named, message) {
        (Named::Route(Route::Mapper), DRV_QUERYMAPID)
        | (Named::Handle(Route::Device), DRV_QUERYDEVICEINTERFACESIZE)
        | (Named::Route(Route::Device) | Named::Handle(Route::Device), WODM_INIT | WODM_BUSY | WODM_LAST | DRV_QUERYMAPID | DRV_USER | DRV_END) => Some(Told::Value(MMSYSERR_NOTSUPPORTED)),
        (Named::Route(Route::Device) | Named::Handle(Route::Device), WODM_GETNUMDEVS) => Some(Told::Value(DRIVER_DEVICES)),
        (Named::Handle(Route::Mapper), WODM_GETNUMDEVS) => Some(Told::Value(MAPPER_DEVICES)),
        (Named::Route(Route::Device) | Named::Handle(Route::Device), WODM_GETDEVCAPS | WODM_OPEN) | (Named::Route(Route::Device), WODM_GETVOLUME) => Some(Told::Value(MMSYSERR_NODRIVER)),
        (Named::Handle(_), WODM_GETVOLUME) => Some(Told::Volume),
        (Named::Route(Route::Device), DRV_QUERYDEVICEINTERFACESIZE) => Some(Told::NameLen),
        (Named::Route(_) | Named::Handle(_), _) => None,
    }
}

/// DWORD_PTR の引数の指す番地。4 GiB を超える番地は書けない。
fn pointer(value: SizeT) -> Result<Va, Halt> {
    u32::try_from(value.0).map(Va::new).map_err(|_| Halt::Refused(WaveInfoCase::UnwritableWaveAnswer.into()))
}

/// waveOutMessage。
///
/// # 契約
/// - 拒む: Windows 実機で測っていないメッセージ、書けない出力先
/// - 後: 無い装置は MMSYSERR_BADDEVICEID。他は [`told`] の答えで、音量のメッセージの成功だけが最後のエラーを変えうる @test(prop_only_measured_messages_are_answered) @test(sake::guests waveinfo::the_default_host_matches_windows)
///
/// # Errors
///
/// 測っていないメッセージと書けない出力先は拒む。
pub fn wave_out_message<W: Opening>(mut view: Waving<'_, W>, (wave, message, one, _two): (WaveOut, MessageNumber, SizeT, SizeT)) -> Result<Answer, Halt> {
    let Some(named) = view.named(wave.0) else { return Ok(Answer::new(MMSYSERR_BADDEVICEID)) };
    match told(named, message.0).ok_or(Halt::Refused(WaveInfoCase::UnmeasuredWaveMessage.into()))? {
        Told::Value(value) => Ok(Answer::new(value)),
        Told::Volume => view.tell_volume(pointer(one)?),
        Told::NameLen => view.tell(pointer(one)?, INTERFACE_SIZE),
    }
}
