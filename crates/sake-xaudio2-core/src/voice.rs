//! 声と、その送り先。
//!
//! 声の名前 ([`VoiceId`]) はアプリの持つ番地で、ここでは区別するためだけに使う。

mod source;
pub use self::source::{Source};
pub(super) use self::source::{Course};
mod routing;
pub use self::routing::{Filter, SendFiltering, Send};
pub use self::routing::USE_FILTER;
use sake_num::{Absent, OrAbsent as _};
use sake_raster::single::narrow;
use sake_save::Save;

use crate::filter::Memory;
use crate::rack::Rack;
use crate::units::{Channels, Rate};

/// XAUDIO2_VOICE_NOPITCH。
pub const NO_PITCH: u32 = 2;
/// XAUDIO2_VOICE_NOSRC。
pub const NO_SRC: u32 = 4;

/// 声の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct VoiceId(pub u32);

/// 知らせの受け手 (IXAudio2VoiceCallback か IXAudio2EngineCallback) の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Listener(pub u32);

/// 声の種類。
#[derive(Clone, Debug, PartialEq, Save)]
pub enum Kind {
    /// ソース声。
    Source(Box<Source>),
    /// 混ぜる声。
    Submix {
        /// 混ぜる段 (ProcessingStage)。
        stage: u32,
    },
    /// 主の声。
    Master,
}

/// 声。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Voice {
    /// 作った時の旗。
    pub(crate) flags: u32,
    /// チャンネルの数。
    pub(crate) channels: Channels,
    /// 周波数。
    pub(crate) rate: Rate,
    /// 送り先。
    pub(crate) sends: Vec<Send>,
    /// 頼まれた音量。
    pub(crate) volume: f32,
    /// 頼まれたチャンネルごとの音量。
    pub(crate) levels: Vec<f32>,
    /// 使っているフィルタ。
    pub(crate) filter: Filter,
    /// 次の拍から使うフィルタ。
    pub(crate) next_filter: Option<Filter>,
    /// 種類。
    pub(crate) kind: Kind,
    /// 声のフィルタの、チャンネルごとの状態。
    pub(crate) memory: Vec<Memory>,
    /// 効果の列。
    pub(crate) rack: Rack,
}

impl Voice {
    /// 作ったばかりの声 (音量 1、初めのフィルタ)。
    #[must_use]
    pub fn new(flags: u32, channels: Channels, rate: Rate, sends: Vec<Send>, kind: Kind) -> Voice {
        let levels = vec![1.0; usize::from(channels.count())];
        Voice { flags, channels, rate, sends, volume: 1.0, levels, filter: Filter::FIRST, next_filter: None, kind, memory: Vec::new(), rack: Rack::default() }
    }

    /// 作った時の旗。
    #[must_use]
    pub const fn flags(&self) -> u32 {
        self.flags
    }

    /// チャンネルの数。
    #[must_use]
    pub const fn channels(&self) -> Channels {
        self.channels
    }

    /// 周波数。
    #[must_use]
    pub const fn rate(&self) -> Rate {
        self.rate
    }

    /// 送り先。
    #[must_use]
    pub fn sends(&self) -> &[Send] {
        &self.sends
    }

    /// `to` への送り。`to` が 0 なら、一つだけの送り。
    #[must_use]
    pub fn send_to(&self, to: u32) -> Option<&Send> {
        match (to, self.sends()) {
            (0, [only]) => Some(only),
            (0, _) => None,
            (_, sends) => sends.iter().find(|send| send.to().0 == to),
        }
    }

    /// 頼まれた音量 (GetVolume の答え)。
    #[must_use]
    pub const fn volume(&self) -> f32 {
        self.volume
    }

    /// 頼まれたチャンネルごとの音量 (GetChannelVolumes の答え)。
    #[must_use]
    pub fn levels(&self) -> &[f32] {
        &self.levels
    }

    /// 使っているフィルタ (GetFilterParameters の答え)。
    #[must_use]
    pub const fn filter(&self) -> Filter {
        self.filter
    }

    /// 種類。
    #[must_use]
    pub const fn kind(&self) -> &Kind {
        &self.kind
    }

    /// ソース声の状態。
    #[must_use]
    pub fn source(&self) -> Option<&Source> {
        match &self.kind {
            Kind::Source(source) => Some(source),
            Kind::Submix { .. } | Kind::Master => None,
        }
    }

    /// ソース声の状態を変えるために借りる。
    pub(crate) fn source_mut(&mut self) -> Option<&mut Source> {
        match &mut self.kind {
            Kind::Source(source) => Some(source),
            Kind::Submix { .. } | Kind::Master => None,
        }
    }

    /// 次の拍で、アプリに見えることも、値を変えることも、鳴らすこともないか。
    pub(crate) fn quiet(&self) -> bool {
        let settled = self.next_filter.is_none() && self.sends.iter().all(|send| send.next_filter.is_none());
        // 鳴らす標本の無くなった声は、次の拍でフィルタの状態を初めに戻す。
        let forgotten = self.memory.is_empty() && self.sends.iter().all(|send| send.memory.is_empty());
        // 混ぜる声と主の声の効果は、入力が無くても毎拍音を通す。
        if self.source().is_none() && !self.rack.is_empty() {
            return false;
        }
        self.source().map(|source| source.next_ratio.is_none() && (!source.running || (settled && forgotten && source.listener.is_none() && source.queue.starved()))).absent(Absent::NotFound, settled && forgotten)
    }

    /// 効果の列。
    #[must_use]
    pub const fn rack(&self) -> &Rack {
        &self.rack
    }

    /// 声の番を終える: 止まったソース声の他は、頼まれたフィルタと、置いてあった音量を使い始める。GetFilterParameters に新しい値が
    /// 見えるのは、その声の番の知らせが済んだ後 (guest/xaudiocross.golden の across.filter)。
    pub(crate) fn finish_turn(&mut self) {
        if self.source().is_none_or(|source| source.running) {
            self.filter = self.next_filter.take().absent(Absent::Unset, self.filter);
            for send in &mut self.sends {
                send.filter = send.next_filter.take().absent(Absent::Unset, send.filter);
                send.blend.pass();
            }
        }
    }

    /// 送り `send` の行列に、声のチャンネルごとの音量と、送り先の声 `target` の音量を掛けたもの。ソース声なら声の音量も掛かる。
    /// 測っていない既定の行列なら `None`。
    pub(crate) fn blended(&self, send: &Send, target: &Voice) -> Option<Vec<f32>> {
        let matrix = send.matrix.as_ref()?;
        let own = if self.source().is_some() { self.volume } else { 1.0 };
        let row = self.levels.iter().map(|level| f64::from(level * own));
        Some(matrix.gains().iter().zip(row.cycle()).map(|(gain, level)| narrow(level * f64::from(*gain) * f64::from(target.volume))).collect())
    }
}

#[cfg(test)]
pub(crate) mod tests;
