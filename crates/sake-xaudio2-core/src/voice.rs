//! 声と、その送り先。
//!
//! 声の名前 ([`VoiceId`]) はアプリの持つ番地で、ここでは区別するためだけに使う。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_raster::single::narrow;
use sake_save::Save;

use crate::blend::Blend;
use crate::filter::Memory;
use crate::format::Format;
use crate::levels::Matrix;
use crate::pace::{Pace, Position};
use crate::queue::SourceQueue;
use crate::rack::Rack;
use crate::resample::{History, Input};
use crate::units::{Channels, Frames, Rate, Ratio};

/// 声の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct VoiceId(pub u32);

/// 知らせの受け手 (IXAudio2VoiceCallback か IXAudio2EngineCallback) の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Listener(pub u32);

/// フィルタを使う声の旗 (XAUDIO2_VOICE_USEFILTER)。
pub(crate) const USE_FILTER: u32 = 8;
/// Q の逆数の上限 (XAUDIO2_MAX_FILTER_ONEOVERQ)。
const MOST_DAMPING: f32 = 1.5;
/// フィルタの種類の数。
const KINDS: u32 = 6;
/// 一次の低域 (LowPassOnePoleFilter)。
const ONE_POLE_LOW: u32 = 4;

/// 声のフィルタ (XAUDIO2_FILTER_PARAMETERS)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
#[save(valid = |filter: &Filter| Filter::new(filter.kind, filter.frequency, filter.damping).is_some())]
pub struct Filter {
    /// 種類 (XAUDIO2_FILTER_TYPE)。
    #[save(1)]
    kind: u32,
    /// 周波数。
    #[save(2)]
    frequency: f32,
    /// Q の逆数。
    #[save(3)]
    damping: f32,
}

impl Filter {
    /// 声を作った時のフィルタ: 一次の低域の、何も落とさないもの。
    pub const FIRST: Filter = Filter { kind: ONE_POLE_LOW, frequency: 1.0, damping: 1.0 };

    /// アプリの頼んだフィルタ。
    ///
    /// # 契約
    /// - 拒む: 種類が 5 を越える、周波数が 0 から 1 の外、Q の逆数が 0 以下か 1.5 を越えるなら `None` @kani(xaudio2_filters_are_bounded)
    #[must_use]
    pub fn new(kind: u32, frequency: f32, damping: f32) -> Option<Filter> {
        let taken = kind < KINDS && (0.0..=1.0).contains(&frequency) && damping > 0.0 && damping <= MOST_DAMPING;
        taken.then_some(Filter { kind, frequency, damping })
    }

    /// XAUDIO2_FILTER_PARAMETERS の三つの語。
    #[must_use]
    pub const fn words(self) -> [u32; 3] {
        [self.kind, self.frequency.to_bits(), self.damping.to_bits()]
    }

    /// 音を変えるフィルタか。
    pub(crate) fn sounds(self) -> bool {
        self.kind != ONE_POLE_LOW || self.frequency < 1.0
    }
}

/// 送りのフィルタを使うか (XAUDIO2_SEND_USEFILTER)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum SendFiltering {
    /// 使わない。
    #[save(1)]
    Without,
    /// 使える。
    #[save(2)]
    With,
}

/// 声の一つの送り先。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Send {
    /// 送り先の声。
    #[save(1)]
    pub(crate) to: VoiceId,
    /// 送りのフィルタを使えるか。
    #[save(2)]
    pub(crate) filtering: SendFiltering,
    /// 頼まれた行列。測っていない既定の行列なら `None`。
    #[save(3)]
    pub(crate) matrix: Option<Matrix>,
    /// 使っているフィルタ。
    #[save(4)]
    pub(crate) filter: Filter,
    /// 次に標本を通す拍から使うフィルタ。
    #[save(5)]
    pub(crate) next_filter: Option<Filter>,
    /// 鳴らすのに使う、音量と行列を掛けたもの。
    #[save(6)]
    pub(crate) blend: Blend,
    /// 送りのフィルタの、声のチャンネルごとの状態。
    #[save(7, absent = Vec::new())]
    pub(crate) memory: Vec<Memory>,
}

impl Send {
    /// 送り先の声。
    #[must_use]
    pub const fn to(&self) -> VoiceId {
        self.to
    }

    /// 送りのフィルタを使えるか。
    #[must_use]
    pub const fn filtering(&self) -> SendFiltering {
        self.filtering
    }

    /// 頼まれた行列 (GetOutputMatrix の答え)。
    #[must_use]
    pub const fn matrix(&self) -> Option<&Matrix> {
        self.matrix.as_ref()
    }

    /// 使っているフィルタ (GetOutputFilterParameters の答え)。
    #[must_use]
    pub const fn filter(&self) -> Filter {
        self.filter
    }
}

/// ソース声だけの状態。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Source {
    /// 形式。
    #[save(1)]
    pub(crate) format: Format,
    /// 比の上限。
    #[save(2)]
    pub(crate) most: Ratio,
    /// 使っている比。
    #[save(3)]
    pub(crate) ratio: Ratio,
    /// 声の次の番から使う比。
    #[save(4)]
    pub(crate) next_ratio: Option<Ratio>,
    /// 知らせの受け手。
    #[save(5)]
    pub(crate) listener: Option<Listener>,
    /// Start してあるか。
    #[save(6)]
    pub(crate) running: bool,
    /// 待ち行列。
    #[save(7)]
    pub(crate) queue: SourceQueue,
    /// この拍で使った標本 (声のチャンネルの順)。
    #[save(8)]
    pub(crate) taken: Vec<f32>,
    /// 前の拍までに使って、まだ出していない標本。
    #[save(9, absent = Vec::new())]
    held: Vec<f32>,
    /// この拍の進みと、初めの位置。
    #[save(10, absent = None)]
    pub(crate) course: Option<Course>,
    /// 周波数の変換が読む、直前の標本。
    #[save(11, absent = History::default())]
    history: History,
}

/// 拍の進みと、初めの位置。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub(crate) struct Course {
    /// 進み。
    #[save(1)]
    pub(crate) pace: Pace,
    /// 初めの位置。
    #[save(2)]
    pub(crate) from: Position,
}

impl Source {
    /// 作ったばかりの、止まっているソース声。
    #[must_use]
    pub const fn new(format: Format, most: Ratio, listener: Option<Listener>) -> Source {
        Source { format, most, ratio: Ratio::ONE, next_ratio: None, listener, running: false, queue: SourceQueue::new(), taken: Vec::new(), held: Vec::new(), course: None, history: History::EMPTY }
    }

    /// 拍の終わりに、前の残りとこの拍で使った標本から `served` 標本を出すものにする。待ち行列の持つ数の残りを持ち越す。
    /// 出すものは、送り先の周波数に変換した後の標本。出すものに音があるか。
    pub(crate) fn serve(&mut self, served: Frames) -> bool {
        let channels = usize::from(self.format.channels().count());
        let samples = |frames: u32| usize::clamped(frames).saturating_mul(channels);
        let mut ready = std::mem::take(&mut self.held);
        ready.append(&mut self.taken);
        self.held = ready.split_off(samples(served.0).min(ready.len()));
        self.held.truncate(samples(self.queue.held()));
        self.taken = ready;
        if let Some(Course { pace, from }) = self.course.take() {
            self.convert(served, pace, from);
        }
        self.taken.iter().any(|sample| *sample != 0.0)
    }

    /// 使った標本 (`served` 個) を、位置 `from` から進み `pace` で出す標本に変える。要る標本が一つも無かった拍は何も出さず、
    /// 直前の標本も忘れる (guest/xaudiorate.golden の hungry)。足りない分は無音を使う。
    fn convert(&mut self, served: Frames, pace: Pace, from: Position) {
        let channels = usize::from(self.format.channels().count());
        let need = pace.need(from);
        if need != Frames(0) && served == Frames(0) {
            self.history = History::default();
            return;
        }
        let mut used = std::mem::take(&mut self.taken);
        let places = pace.places(from);
        if places.is_some() {
            used.resize(usize::clamped(need.0).saturating_mul(channels), 0.0);
        }
        let input = Input { samples: &used, channels };
        let heard = places.map(|places| self.history.read(input, &places));
        self.history.keep(input);
        self.taken = heard.absent(Absent::Declined, used);
    }

    /// 形式。
    #[must_use]
    pub const fn format(&self) -> Format {
        self.format
    }

    /// 比の上限。
    #[must_use]
    pub const fn most(&self) -> Ratio {
        self.most
    }

    /// 使っている比 (GetFrequencyRatio の答え)。
    #[must_use]
    pub const fn ratio(&self) -> Ratio {
        self.ratio
    }

    /// Start してあるか。
    #[must_use]
    pub const fn running(&self) -> bool {
        self.running
    }

    /// 待ち行列。
    #[must_use]
    pub const fn queue(&self) -> &SourceQueue {
        &self.queue
    }

    /// 頼まれた比を使い始める。
    pub(crate) fn pass_ratio(&mut self) {
        self.ratio = self.next_ratio.take().absent(Absent::Unset, self.ratio);
    }
}

/// 声の種類。
#[derive(Clone, Debug, PartialEq, Save)]
pub enum Kind {
    /// ソース声。
    #[save(1)]
    Source(#[save(1)] Box<Source>),
    /// 混ぜる声。
    #[save(2)]
    Submix {
        /// 混ぜる段 (ProcessingStage)。
        #[save(1)]
        stage: u32,
    },
    /// 主の声。
    #[save(3)]
    Master,
}

/// 声。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Voice {
    /// 作った時の旗。
    #[save(1)]
    pub(crate) flags: u32,
    /// チャンネルの数。
    #[save(2)]
    pub(crate) channels: Channels,
    /// 周波数。
    #[save(3)]
    pub(crate) rate: Rate,
    /// 送り先。
    #[save(4)]
    pub(crate) sends: Vec<Send>,
    /// 頼まれた音量。
    #[save(5)]
    pub(crate) volume: f32,
    /// 頼まれたチャンネルごとの音量。
    #[save(6)]
    pub(crate) levels: Vec<f32>,
    /// 使っているフィルタ。
    #[save(7)]
    pub(crate) filter: Filter,
    /// 次の拍から使うフィルタ。
    #[save(8)]
    pub(crate) next_filter: Option<Filter>,
    /// 種類。
    #[save(9)]
    pub(crate) kind: Kind,
    /// 声のフィルタの、チャンネルごとの状態。
    #[save(10, absent = Vec::new())]
    pub(crate) memory: Vec<Memory>,
    /// 効果の列。
    #[save(11, absent = Rack::default())]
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
