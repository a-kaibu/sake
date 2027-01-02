//! midiOut の装置 (guest/midiout.golden): 一度に開ける装置は一つで、音はホストが合成する。

use sake_save::Save;

pub use crate::wave::open::{Notify, Route};

pub mod calls;
pub mod caps;
pub mod cases;
pub mod headers;
pub mod message;
pub mod query;
#[cfg(test)]
mod tests;

/// 装置を開いた通知 (MM_MOM_OPEN と MOM_OPEN は同じ番号)。
pub const MOM_OPEN: u32 = 0x3C7;
/// 装置を閉じた通知。
pub const MOM_CLOSE: u32 = 0x3C8;
/// 長いメッセージを送り終えた通知。
pub const MOM_DONE: u32 = 0x3C9;

/// MMSYSERR_NOERROR。
pub(super) const NOERROR: u32 = 0;
/// MMSYSERR_BADDEVICEID。
pub(super) const BADDEVICEID: u32 = 2;
/// MMSYSERR_ALLOCATED。
pub(super) const ALLOCATED: u32 = 4;
/// MMSYSERR_INVALHANDLE。
pub(super) const INVALHANDLE: u32 = 5;
/// MMSYSERR_NODRIVER。
pub(super) const NODRIVER: u32 = 6;
/// MMSYSERR_NOTSUPPORTED。
pub(super) const NOTSUPPORTED: u32 = 8;
/// MMSYSERR_INVALFLAG。
pub(super) const INVALFLAG: u32 = 10;
/// MMSYSERR_INVALPARAM。
pub(super) const INVALPARAM: u32 = 11;
/// MIDIERR_UNPREPARED。
pub(super) const UNPREPARED: u32 = 64;

/// 開いた装置。
#[derive(Clone, Copy, Debug, Save)]
pub struct Port {
    /// HMIDIOUT (ホストの音の流れの番号でもある)。
    pub handle: u32,
    /// 開いた先。
    pub route: Route,
    /// 通知の仕方。
    pub notify: Notify,
    /// 省かれる状態バイト (running status)。
    pub running: Option<u8>,
}

/// midiOut の状態。
#[derive(Clone, Copy, Debug, Default, Save)]
pub struct Ports {
    /// 開いている装置。
    pub open: Option<Port>,
    /// 合成器の音量 (変えていなければ `None`)。左右を持たず、下の語が両方になる。
    synth: Option<u32>,
    /// MIDI マッパーの音量 (変えていなければ `None`)。
    mapper: Option<u32>,
}

impl Ports {
    /// `handle` の開いている装置。
    ///
    /// # 契約
    /// - 後: 開いていて番号が同じなら、その装置 @test(a_handle_names_only_the_open_port)
    #[must_use]
    pub fn port(&self, handle: u32) -> Option<Port> {
        self.open.filter(|port| port.handle == handle)
    }

    /// 先 `route` の音量。
    ///
    /// # 契約
    /// - 後: 変えていなければ最大 @test(the_synth_keeps_one_level)
    #[must_use]
    pub fn volume(&self, route: Route) -> u32 {
        let volume = match route {
            Route::Device => self.synth,
            Route::Mapper => self.mapper,
        };
        sake_num::OrAbsent::absent(volume, sake_num::Absent::Omitted, u32::MAX)
    }

    /// 先 `route` の音量を `volume` にして、記録した値を返す。
    ///
    /// # 契約
    /// - 後: 合成器は下の語を左右にした値、マッパーはそのままの値 @test(the_synth_keeps_one_level)
    pub const fn set_volume(&mut self, route: Route, volume: u32) -> u32 {
        match route {
            Route::Device => {
                let [low, high, ..] = volume.to_le_bytes();
                let level = u32::from_le_bytes([low, high, low, high]);
                self.synth = Some(level);
                level
            }
            Route::Mapper => {
                self.mapper = Some(volume);
                volume
            }
        }
    }
}
