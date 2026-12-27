//! waveOutMessage が答える知らせ。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{MessageNumber, Param, WaveOut};
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use super::super::Winmm;
use super::*;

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

/// # 契約
/// - 拒む: Windows 実機で測っていないメッセージ、書けない出力先は `Unsupported`
/// - 後: 無い装置は MMSYSERR_BADDEVICEID。他は [`told`] の答えで、音量のメッセージの成功だけが [`volume::succeeded`] の最後のエラー @test(sake::guests waveinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (WaveOut, MessageNumber, Param, Param)) -> Result<Reply, End>)]
pub(super) fn wave_out_message(ctx: &mut Ctx<'_, '_, Winmm>, (wave, message, one, _two): (WaveOut, MessageNumber, Param, Param)) -> Result<Reply, End> {
    const API: &str = "waveOutMessage";
    let Some(named) = named(ctx, wave.0) else { return Ok(Reply::Return(MMSYSERR_BADDEVICEID)) };
    match told(named, message.0).ok_or(unsupported(API, WinmmCase::UnmeasuredWaveMessage))? {
        Told::Value(value) => Ok(Reply::Return(value)),
        Told::Volume => tell_volume(ctx, API, one.0),
        Told::NameLen => answer(ctx, API, one.0, INTERFACE_SIZE),
    }
}
