//! フィルタグラフの状態: ポインタの種類と、グラフごとの音楽・音量・出来事の知らせ先。

use kome::{ObjectId, ThreadId, TimerId};
use sake_host::SoundStream;
use sake_save::Save;

use crate::playback::Playback;

/// E_NOTIMPL。
const E_NOTIMPL: u32 = 0x8000_4001;
/// E_FAIL。
pub(crate) const E_FAIL: u32 = 0x8000_4005;
/// E_INVALIDARG。
pub(crate) const E_INVALIDARG: u32 = 0x8007_0057;
/// VFW_E_MONO_AUDIO_HW (左右の釣り合いを変えられない)。
const VFW_E_MONO_AUDIO_HW: u32 = 0x8004_0253;
/// IBasicAudio の音量の下限 (百分の一デシベル)。上限は 0。
const VOLUME_FLOOR: i32 = -10_000;

#[cfg(kani)]
mod proofs;

/// フィルタグラフのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Face {
    /// IGraphBuilder (と、表の頭が同じ IFilterGraph)。
    Builder,
    /// IMediaControl。
    Control,
    /// IMediaEvent (と、表の頭が同じ IMediaEventEx)。
    Event,
    /// IBasicAudio。
    Audio,
    /// IUnknown。
    Unknown,
}

/// 出来事のイベント (ゲストの quartz.dll が GetEventHandle で返すもの) と、終わりの時刻にそれを立てるタイマ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Lamp {
    /// 出来事のイベント。
    pub object: ObjectId,
    /// 終わりの時刻にイベントを立てるタイマ。
    pub timer: TimerId,
}

/// SetNotifyWindow の宛先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Window {
    /// 宛先のウィンドウ。
    pub hwnd: u32,
    /// 投函するメッセージ。
    pub message: u32,
    /// メッセージの lparam。
    pub data: u32,
}

/// 一つのフィルタグラフの、音楽の状態。
#[derive(Clone, Copy, Debug, Default, Save)]
pub struct Graph {
    /// 読み込んだ音楽の流れと再生。
    pub song: Option<(SoundStream, Playback)>,
    /// 最後に頼まれた音量。
    pub(crate) volume: i32,
    /// GetEventHandle のイベント。
    pub lamp: Option<Lamp>,
    /// SetNotifyFlags の旗 (AM_MEDIAEVENT_NONOTIFY は 1)。
    pub flags: u32,
    /// EC_CLOCK_CHANGED を出したか。
    pub clocked: bool,
    /// SetNotifyWindow の宛先。
    pub window: Option<Window>,
    /// 終わりの時刻にメッセージを投函するスレッドと、それを起こす印。
    pub service: Option<(ThreadId, ObjectId)>,
}

impl Graph {
    /// IBasicAudio::put_Volume の答え。
    ///
    /// # 契約
    /// - 後: 音楽を読み込んでいなければ E_NOTIMPL、-10000 から 0 の外は E_INVALIDARG。他は値を覚えて E_FAIL @kani(quartz_audio_answers) @test(sake::guests graphmidi::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, i32) -> u32)]
    pub(crate) fn set_volume(&mut self, volume: i32) -> u32 {
        if self.song.is_none() {
            return E_NOTIMPL;
        }
        if !(VOLUME_FLOOR..=0).contains(&volume) {
            return E_INVALIDARG;
        }
        self.volume = volume;
        E_FAIL
    }

    /// IBasicAudio::get_Volume の書く音量。
    ///
    /// # 契約
    /// - 拒む: 音楽を読み込んでいなければ E_NOTIMPL
    /// - 後: 最後に頼まれた音量 (初めは 0) @kani(quartz_audio_answers) @test(sake::guests graphmidi::the_default_host_matches_windows)
    pub(crate) const fn volume(&self) -> Result<i32, u32> {
        if self.song.is_none() { Err(E_NOTIMPL) } else { Ok(self.volume) }
    }

    /// 左右の釣り合いの方法の答え。
    ///
    /// # 契約
    /// - 後: 音楽を読み込んでいなければ E_NOTIMPL、他は VFW_E_MONO_AUDIO_HW @kani(quartz_audio_answers) @test(sake::guests graphmidi::the_default_host_matches_windows)
    pub(crate) const fn balance(&self) -> u32 {
        if self.song.is_none() { E_NOTIMPL } else { VFW_E_MONO_AUDIO_HW }
    }
}
