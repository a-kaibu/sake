//! 一つのエンジンの状態と、アプリの頼みの扱い。拍の進みは [`crate::pass`]。
//!
//! ゲストの手続きを呼ぶ、標本を読む、音を渡す、待つ、は呼ぶ側が行う。ここは、次に何をするかを値で返す。
//!
//! 頼みがいつ効くかは、呼んだスレッドで決まる (guest/xaudiocross.golden)。鳴らすスレッドの知らせの中で頼んだ音量・開始・停止・掃き出し・
//! 流れの終わりは次の拍の始めに頼んだ順で行い、他の頼みはすぐ行う (比とフィルタと行列は声の次の番から効く)。他のスレッドの頼みは、
//! どれも次の拍の始めに頼んだ順で行う。止めたエンジンでは、どれもすぐ行う。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::collections::VecDeque;
use std::num::NonZeroU32;

use sake_save::Save;

use crate::blend::Blend;
use crate::effects::Opened;
use crate::levels::Matrix;
use crate::pass::{Notice, Pass, Tell};
use crate::quantum::{Elapsed, PassNumber, Quantum};
use crate::queue::{Buffer, Flush, Full, Joining};
use crate::rack::Rack;
use crate::units::{Frames, Rate, Ratio};
use crate::voice::{Filter, Kind, Listener, Send, SendFiltering, Voice, VoiceId};

#[cfg(test)]
mod tests;

/// 仮想の時刻 (ナノ秒)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Time(pub u64);

/// 頼んだスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caller {
    /// 鳴らすスレッド (知らせの中)。
    Sound,
    /// 他のスレッド。
    Other,
}

/// 鳴っている声が無い間の振る舞い。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Idling {
    /// 拍を続ける。
    #[save(1)]
    Ticks,
    /// 止まる (XAUDIO2_STOP_ENGINE_WHEN_IDLE)。
    #[save(2)]
    Stops,
}

/// 操作の組 (OperationSet)。0 (すぐ) ではない番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct OperationSet(pub NonZeroU32);

/// 声への一つの変更。
#[derive(Clone, Debug, PartialEq, Save)]
pub enum Change {
    /// 音量を頼んで作り直した、送り先への音量 (SetVolume、SetChannelVolumes)。
    #[save(1)]
    Blend {
        /// 送り先。
        #[save(1)]
        to: VoiceId,
        /// 音量。
        #[save(2)]
        gains: Vec<f32>,
    },
    /// 行列を頼んで作り直した、送り先への音量 (SetOutputMatrix)。
    #[save(2)]
    Matrix {
        /// 送り先。
        #[save(1)]
        to: VoiceId,
        /// 音量。
        #[save(2)]
        gains: Vec<f32>,
    },
    /// 送りが替わって、効く所の無くなった変更。
    #[save(3)]
    Unlinked,
    /// SetFilterParameters。
    #[save(4)]
    Filter(#[save(1)] Filter),
    /// SetOutputFilterParameters。
    #[save(5)]
    SendFilter {
        /// 送り先。
        #[save(1)]
        to: VoiceId,
        /// フィルタ。
        #[save(2)]
        filter: Filter,
    },
    /// SetFrequencyRatio。
    #[save(6)]
    Ratio(#[save(1)] Ratio),
    /// Start。
    #[save(7)]
    Start,
    /// Stop。
    #[save(8)]
    Stop,
    /// ExitLoop。
    #[save(9)]
    ExitLoop,
    /// FlushSourceBuffers。
    #[save(10)]
    Flush,
    /// Discontinuity。
    #[save(11)]
    Discontinuity,
    /// 他のスレッドの足したバッファを使えるようにする。
    #[save(12)]
    Join,
    /// EnableEffect と DisableEffect。
    #[save(13)]
    EffectSwitch {
        /// 効果の番号。
        #[save(1)]
        at: u32,
        /// 掛けるか。
        #[save(2)]
        on: bool,
    },
    /// SetEffectParameters。
    #[save(14)]
    EffectParameters {
        /// 効果の番号。
        #[save(1)]
        at: u32,
        /// パラメータ。
        #[save(2)]
        bytes: Vec<u8>,
    },
}

impl Change {
    /// 送りが替わった: 送りへの変更は、効く所が無くなる。
    fn unlink(&mut self) {
        if matches!(self, Change::Blend { .. } | Change::Matrix { .. } | Change::SendFilter { .. }) {
            *self = Change::Unlinked;
        }
    }

    /// 鳴らすスレッドの知らせの中で頼んでも、次の拍の始めまで待つ変更か。
    const fn waits(&self) -> bool {
        match self {
            Change::Blend { .. } | Change::Start | Change::Stop | Change::Flush | Change::Discontinuity | Change::Join => true,
            Change::Matrix { .. } | Change::Unlinked | Change::Filter(_) | Change::SendFilter { .. } | Change::Ratio(_) | Change::ExitLoop | Change::EffectSwitch { .. } | Change::EffectParameters { .. } => false,
        }
    }
}

/// CommitChanges を待つ変更。
#[derive(Clone, Debug, PartialEq, Save)]
struct Deferred {
    /// 操作の組。
    #[save(1)]
    set: OperationSet,
    /// 声。
    #[save(2)]
    voice: VoiceId,
    /// 変更。
    #[save(3)]
    change: Change,
}

/// 次の拍の始めに行う変更。
#[derive(Clone, Debug, PartialEq, Save)]
pub(crate) struct Order {
    /// 声。
    #[save(1)]
    pub(crate) voice: VoiceId,
    /// 変更。
    #[save(2)]
    pub(crate) change: Change,
}

/// 拍の時計。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
struct Clock {
    /// 数え始めた時刻。
    #[save(1)]
    start: Time,
    /// 次の拍の番号。
    #[save(2)]
    next: PassNumber,
}

/// 拍の間にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idle {
    /// 拍を始めたか、眠りから覚めた。
    Ready,
    /// この時刻まで待つ。
    Until(Time),
    /// 起こされるまで眠る。
    Sleep,
}

/// 送り先の列を受けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendsError {
    /// XAUDIO2_E_INVALID_CALL で断る。
    Refused,
    /// このエンジンの声ではない番地を指している。
    NotVoice,
}

/// 送る側の声。
#[derive(Clone, Copy, Debug)]
pub struct Sender {
    /// 混ぜる声なら、その段。
    pub stage: Option<u32>,
    /// チャンネルの数。
    pub channels: crate::units::Channels,
    /// 話者の配置がチャンネルの数の既定の配置か。
    pub speakers: crate::format::Speakers,
    /// 送り先と同じでなければならない周波数 (XAUDIO2_VOICE_NOSRC の声)。
    pub fixed: Option<Rate>,
}

/// アプリの頼んだ一つの送り。
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// 送り先。
    pub to: VoiceId,
    /// フィルタの旗。
    pub filtering: SendFiltering,
}

/// エンジンを解放する時の、効果の順。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Departing {
    /// Reset を呼ぶ順。
    pub resets: Vec<Opened>,
    /// 外す順。
    pub unlocks: Vec<Opened>,
}

/// 段 `stage` (ソース声なら `None`) の声から、段 `target` (主の声なら `None`) の声へ送れるか。
///
/// # 契約
/// - 後: 主の声へは送れ、混ぜる声へは、ソース声か、より低い段の声だけが送れる @kani(xaudio2_sends_climb)
#[flux_rs::spec(fn(Option<u32>, Option<u32>) -> bool)]
pub(crate) const fn climbs(stage: Option<u32>, target: Option<u32>) -> bool {
    match (stage, target) {
        (_, None) | (None, Some(_)) => true,
        (Some(from), Some(to)) => from < to,
    }
}

/// GetPerformanceData の数える声の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Census {
    /// 鳴っているソース声。
    pub active: usize,
    /// ソース声の全て。
    pub sources: usize,
    /// 鳴っている声の届く混ぜる声。
    pub submixes: usize,
    /// 使っている行列。
    pub matrices: usize,
    /// 出力の遅れの標本の数。
    pub latency: Frames,
}

/// 一つのエンジン。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Engine {
    /// 拍の長さ。
    #[save(1)]
    pub(crate) quantum: Quantum,
    /// 鳴っている声が無い間の振る舞い。
    #[save(2)]
    idling: Idling,
    /// エンジンの知らせの受け手 (登録した順。同じものも二度)。
    #[save(3)]
    listeners: Vec<Listener>,
    /// StopEngine で止めたか。
    #[save(4)]
    halted: bool,
    /// 声。
    #[save(5)]
    pub(crate) voices: BTreeMap<VoiceId, Voice>,
    /// 声を作った順。
    #[save(6)]
    pub(crate) made: Vec<VoiceId>,
    /// 主の声。
    #[save(7)]
    master: Option<VoiceId>,
    /// CommitChanges を待つ変更 (頼んだ順)。
    #[save(8)]
    deferred: Vec<Deferred>,
    /// 次の拍の始めに行う変更 (頼んだ順)。
    #[save(9)]
    pub(crate) orders: VecDeque<Order>,
    /// 主の声がある間の時計。
    #[save(10)]
    clock: Option<Clock>,
    /// 行っている拍。
    #[save(11)]
    pub(crate) pass: Option<Pass>,
    /// 鳴らすスレッドが、拍ですることができるまで眠っているか。
    #[save(12)]
    asleep: bool,
    /// 無音でない標本を使ったことがあるか。
    #[save(13)]
    pub(crate) loud: bool,
}

impl Engine {
    /// 声の無いエンジン。
    #[must_use]
    pub const fn new(quantum: Quantum, idling: Idling) -> Engine {
        Engine {
            quantum,
            idling,
            listeners: Vec::new(),
            halted: false,
            voices: BTreeMap::new(),
            made: Vec::new(),
            master: None,
            deferred: Vec::new(),
            orders: VecDeque::new(),
            clock: None,
            pass: None,
            asleep: false,
            loud: false,
        }
    }

    /// 拍の長さ。
    #[must_use]
    pub const fn quantum(&self) -> Quantum {
        self.quantum
    }

    /// 鳴っている声が無い間の振る舞い。
    #[must_use]
    pub const fn idling(&self) -> Idling {
        self.idling
    }

    /// 止めてあるか。
    #[must_use]
    pub const fn halted(&self) -> bool {
        self.halted
    }

    /// 拍を行っている途中か。
    #[must_use]
    pub const fn passing(&self) -> bool {
        self.pass.is_some()
    }

    /// 主の声。
    #[must_use]
    pub const fn master(&self) -> Option<VoiceId> {
        self.master
    }

    /// 声。
    #[must_use]
    pub fn voice(&self, voice: VoiceId) -> Option<&Voice> {
        self.voices.get(&voice)
    }

    /// 声の数。
    #[must_use]
    pub const fn count(&self) -> usize {
        self.made.len()
    }

    /// 声の名前 (作った順)。
    #[must_use]
    pub fn made(&self) -> &[VoiceId] {
        &self.made
    }

    /// エンジンを解放する時の、声の効果の列の順。効果は声の中では列の順。
    ///
    /// # 契約
    /// - 後: Reset はソース声 (作った順の逆)、混ぜる声 (段の小さい順、同じ段は作った順の逆)、主の声 @test(effects_leave_in_the_measured_order)
    /// - 後: 外すのはソース声 (作った順)、混ぜる声 (段の小さい順、同じ段は作った順)、主の声 @test(effects_leave_in_the_measured_order)
    #[must_use]
    pub fn leaving(&self) -> Departing {
        let ordered = |newest_first: bool| {
            let mut voices: Vec<&Voice> = self.made.iter().filter_map(|voice| self.voices.get(voice)).collect();
            if newest_first {
                voices.reverse();
            }
            voices.sort_by_key(|voice| match voice.kind {
                Kind::Source(_) => (0, 0),
                Kind::Submix { stage } => (1, stage),
                Kind::Master => (2, 0),
            });
            voices.into_iter().flat_map(|voice| voice.rack.opened()).collect()
        };
        Departing { resets: ordered(true), unlocks: ordered(false) }
    }

    /// この声へ送る声があるか (あれば DestroyVoice は何もしない)。
    #[must_use]
    pub fn feeds(&self, voice: VoiceId) -> bool {
        self.voices.values().any(|other| other.sends.iter().any(|send| send.to == voice))
    }

    /// エンジンの知らせの受け手を足す。
    pub fn register(&mut self, listener: Listener) {
        self.listeners.push(listener);
    }

    /// 初めに登録した `listener` を外す。
    pub fn unregister(&mut self, listener: Listener) {
        if let Some(at) = self.listeners.iter().position(|known| *known == listener) {
            self.listeners.remove(at);
        }
    }

    /// 送り先の列を確かめて、送り始めの送りを作る。`asked` が `None` なら主の声だけ。
    ///
    /// # Errors
    /// 主の声が無い、空の列、低い段かソース声への送り、同じ声への二つの送り、周波数の違う声への送り、周波数を変えられない声と違う周波数は
    /// [`SendsError::Refused`]。このエンジンに無い声は [`SendsError::NotVoice`]。
    pub fn sends(&self, sender: Sender, asked: Option<&[Target]>) -> Result<Vec<Send>, SendsError> {
        let master = self.master.ok_or(SendsError::Refused)?;
        let only = [Target { to: master, filtering: SendFiltering::Without }];
        let asked = asked.absent(Absent::Omitted, &only);
        if asked.is_empty() {
            return Err(SendsError::Refused);
        }
        let mut sends: Vec<Send> = Vec::new();
        let mut rate = sender.fixed;
        for target in asked {
            let found = self.voices.get(&target.to).ok_or(SendsError::NotVoice)?;
            let stage = match found.kind {
                Kind::Source(_) => return Err(SendsError::Refused),
                Kind::Submix { stage } => Some(stage),
                Kind::Master => None,
            };
            if !climbs(sender.stage, stage) || rate.is_some_and(|rate| rate != found.rate) || sends.iter().any(|send| send.to == target.to) {
                return Err(SendsError::Refused);
            }
            rate = Some(found.rate);
            let matrix = match sender.speakers {
                crate::format::Speakers::Usual => Matrix::default_for(sender.channels, found.channels),
                crate::format::Speakers::Chosen => None,
            };
            sends.push(Send { to: target.to, filtering: target.filtering, matrix, filter: Filter::FIRST, next_filter: None, blend: Blend::default(), memory: Vec::new() });
        }
        Ok(sends)
    }

    /// 声 `voice` の全ての送りに、今の音量で作った初めの音量を置く。
    fn prepare(&mut self, voice: VoiceId) {
        let Some(found) = self.voices.get(&voice) else { return };
        let made: Vec<Option<Vec<f32>>> = found.sends.iter().map(|send| found.blended(send, self.voices.get(&send.to)?)).collect();
        if let Some(found) = self.voices.get_mut(&voice) {
            for (send, gains) in found.sends.iter_mut().zip(made) {
                send.blend = Blend::first(gains);
            }
        }
    }

    /// 作った声を足す。主の声を足すと、時刻 `now` から拍を数え始める。
    pub fn add(&mut self, voice: VoiceId, made: Voice, now: Time) {
        self.catch_up(now);
        if matches!(made.kind, Kind::Master) {
            self.master = Some(voice);
            self.clock = Some(Clock { start: now, next: PassNumber(1) });
        }
        self.voices.insert(voice, made);
        self.made.push(voice);
        self.prepare(voice);
    }

    /// 声の効果の列を入れ替える。拍の途中では呼ばない。
    pub fn seat(&mut self, voice: VoiceId, rack: Rack) {
        if let Some(found) = self.voices.get_mut(&voice) {
            found.rack = rack;
        }
    }

    /// 全ての声から効果の列を外す。
    pub fn unseat(&mut self) {
        for voice in self.voices.values_mut() {
            voice.rack = Rack::default();
        }
    }

    /// 声を片付ける (DestroyVoice)。
    pub fn remove(&mut self, voice: VoiceId) -> Option<Voice> {
        let gone = self.voices.remove(&voice)?;
        self.made.retain(|made| *made != voice);
        self.deferred.retain(|entry| entry.voice != voice);
        self.orders.retain(|order| order.voice != voice);
        if self.master == Some(voice) {
            self.master = None;
            self.clock = None;
        }
        Some(gone)
    }

    /// 声の送りを替える (SetOutputVoices)。行列とフィルタは初めに戻り、前の送りへの変更は行わない。
    pub fn set_sends(&mut self, voice: VoiceId, sends: Vec<Send>, now: Time) {
        self.catch_up(now);
        let Some(found) = self.voices.get_mut(&voice) else { return };
        found.sends = sends;
        for entry in &mut self.deferred {
            if entry.voice == voice {
                entry.change.unlink();
            }
        }
        for order in &mut self.orders {
            if order.voice == voice {
                order.change.unlink();
            }
        }
        self.prepare(voice);
    }

    /// ソース声の周波数を替える (SetSourceSampleRate)。
    pub fn set_source_rate(&mut self, voice: VoiceId, rate: Rate) {
        let Some(found) = self.voices.get_mut(&voice) else { return };
        if let Some(source) = found.source_mut() {
            source.format = source.format.at_rate(rate);
            found.rate = rate;
        }
    }

    /// バッファを足す (SubmitSourceBuffer)。
    ///
    /// # Errors
    /// 列に空きが無ければ [`Full`]。
    pub fn submit(&mut self, voice: VoiceId, buffer: Buffer, caller: Caller, now: Time) -> Result<(), Full> {
        self.catch_up(now);
        let joining = if caller == Caller::Other && !self.halted { Joining::Later } else { Joining::Now };
        let Some(source) = self.voices.get_mut(&voice).and_then(Voice::source_mut) else { return Ok(()) };
        source.queue.submit(buffer, joining)?;
        if joining == Joining::Later {
            self.orders.push_back(Order { voice, change: Change::Join });
        }
        Ok(())
    }

    /// 声の変更を頼む。組があれば CommitChanges まで溜める。掃き出しをすぐ行う時は、知らせる OnBufferEnd を返す
    /// (戻ったら [`Engine::flush`] で続ける)。
    pub fn change(&mut self, voice: VoiceId, set: Option<OperationSet>, change: Change, caller: Caller, now: Time) -> Option<Tell> {
        self.catch_up(now);
        if let Some(set) = set {
            self.deferred.push(Deferred { set, voice, change });
            return None;
        }
        if self.halted || (caller == Caller::Sound && !change.waits()) {
            return self.act_now(voice, &change);
        }
        self.orders.push_back(Order { voice, change });
        None
    }

    /// 拍を待たずに変更を行う。止めたエンジンでは比もすぐ替わる。
    fn act_now(&mut self, voice: VoiceId, change: &Change) -> Option<Tell> {
        let tell = self.act(voice, change);
        if self.halted && let Some(source) = self.voices.get_mut(&voice).and_then(Voice::source_mut) {
            source.pass_ratio();
        }
        tell
    }

    /// 止めたエンジンの声の掃き出しを、次に知らせる所まで進める。
    pub fn flush(&mut self, voice: VoiceId) -> Option<Tell> {
        self.act(voice, &Change::Flush)
    }

    /// 声に変更を行う。掃き出しは、知らせる受け手のあるバッファを外すごとに、その知らせを返す。
    pub(crate) fn act(&mut self, voice: VoiceId, change: &Change) -> Option<Tell> {
        loop {
            let found = self.voices.get_mut(&voice)?;
            match change {
                Change::Blend { to, gains } | Change::Matrix { to, gains } => {
                    if let Some(send) = found.sends.iter_mut().find(|send| send.to == *to) {
                        send.blend.ask(gains.clone());
                    }
                }
                Change::Unlinked => {}
                Change::Filter(filter) => found.next_filter = Some(*filter),
                Change::SendFilter { to, filter } => {
                    if let Some(send) = found.sends.iter_mut().find(|send| send.to == *to) {
                        send.next_filter = Some(*filter);
                    }
                }
                Change::Ratio(ratio) => found.source_mut()?.next_ratio = Some(*ratio),
                Change::Start => found.source_mut()?.running = true,
                Change::Stop => found.source_mut()?.running = false,
                Change::ExitLoop => found.source_mut()?.queue.exit_loop(),
                Change::Discontinuity => found.source_mut()?.queue.mark(),
                Change::Join => found.source_mut()?.queue.join(),
                Change::EffectSwitch { at, on } => found.rack.switch(*at, *on),
                Change::EffectParameters { at, bytes } => found.rack.ask(*at, bytes.clone()),
                Change::Flush => {
                    let source = found.source_mut()?;
                    let flush = if source.running { Flush::Waiting } else { Flush::All };
                    let context = source.queue.dropped(flush)?;
                    match source.listener {
                        Some(listener) => return Some(Tell { listener, notice: Notice::BufferEnd(context) }),
                        None => continue,
                    }
                }
            }
            return None;
        }
    }

    /// 組 `set` (`None` なら全て) の溜めた変更を、頼んだ順に行う所へ移す (CommitChanges)。
    pub fn commit(&mut self, set: Option<OperationSet>, caller: Caller, now: Time) {
        self.catch_up(now);
        let (due, kept) = std::mem::take(&mut self.deferred).into_iter().partition::<Vec<_>, _>(|entry| set.is_none_or(|set| entry.set == set));
        self.deferred = kept;
        for entry in due {
            if self.halted || (caller == Caller::Sound && entry.change == Change::ExitLoop) {
                // 掃き出しは組を取らないので、溜めた変更はどれも知らせを返さない。
                self.act_now(entry.voice, &entry.change);
            } else {
                self.orders.push_back(Order { voice: entry.voice, change: entry.change });
            }
        }
    }

    /// 声の音量を変える (SetVolume)。混ぜる声と主の声の音量は、そこへ送る声の側で掛かる。
    pub fn set_volume(&mut self, voice: VoiceId, volume: f32, set: Option<OperationSet>, caller: Caller, now: Time) {
        if self.voices.get(&voice).is_none_or(|found| found.volume == volume) {
            return;
        }
        self.catch_up(now);
        let Some(found) = self.voices.get_mut(&voice) else { return };
        let old = std::mem::replace(&mut found.volume, volume);
        let kept = same(&scaled(&found.levels, old), &scaled(&found.levels, volume));
        let mut links: Vec<(VoiceId, VoiceId)> = Vec::new();
        match found.source() {
            Some(_) if kept => {}
            Some(_) => {
                for send in &found.sends {
                    links.push((voice, send.to));
                }
            }
            None => {
                for (from, sender) in &self.voices {
                    for send in &sender.sends {
                        if send.to == voice {
                            links.push((*from, voice));
                        }
                    }
                }
            }
        }
        self.renew(links, set, caller, now);
    }

    /// 声のチャンネルごとの音量を変える (SetChannelVolumes)。`levels` は声のチャンネルの数だけある。
    pub fn set_levels(&mut self, voice: VoiceId, levels: Vec<f32>, set: Option<OperationSet>, caller: Caller, now: Time) {
        self.catch_up(now);
        let Some(found) = self.voices.get_mut(&voice) else { return };
        if levels.len() != usize::from(found.channels.count()) {
            return;
        }
        let own = if found.source().is_some() { found.volume } else { 1.0 };
        let old = std::mem::replace(&mut found.levels, levels);
        let links = if same(&scaled(&old, own), &scaled(&found.levels, own)) { Vec::new() } else { found.sends.iter().map(|send| (voice, send.to)).collect() };
        self.renew(links, set, caller, now);
    }

    /// 送りの列 `links` (送り手と送り先) へ、今の音量で作り直した音量を頼む。
    fn renew(&mut self, links: Vec<(VoiceId, VoiceId)>, set: Option<OperationSet>, caller: Caller, now: Time) {
        for (from, to) in links {
            if let Some(gains) = self.gains(from, to) {
                self.change(from, set, Change::Blend { to, gains }, caller, now);
            }
        }
    }

    /// 声 `voice` の `to` への送りの、今の頼みで作った音量。
    fn gains(&self, voice: VoiceId, to: VoiceId) -> Option<Vec<f32>> {
        let found = self.voices.get(&voice)?;
        found.blended(found.sends.iter().find(|send| send.to == to)?, self.voices.get(&to)?)
    }

    /// 送り `to` の行列を変える (SetOutputMatrix)。送り手と受け手のチャンネルの数の合わない行列と、無い送りは何もしない。
    pub fn set_matrix(&mut self, voice: VoiceId, to: VoiceId, matrix: Matrix, set: Option<OperationSet>, caller: Caller, now: Time) {
        let Some(into) = self.voices.get(&to).map(Voice::channels) else { return };
        let Some(found) = self.voices.get_mut(&voice) else { return };
        if matrix.from() != found.channels || matrix.to() != into {
            return;
        }
        let Some(send) = found.sends.iter_mut().find(|send| send.to == to) else { return };
        if send.matrix.as_ref().is_some_and(|old| same(old.gains(), matrix.gains())) {
            return;
        }
        send.matrix = Some(matrix);
        if let Some(gains) = self.gains(voice, to) {
            self.change(voice, set, Change::Matrix { to, gains }, caller, now);
        }
    }

    /// 次の拍で、アプリに見えることも、値を変えることも、鳴らすこともないか。
    #[must_use]
    pub fn quiet(&self) -> bool {
        self.listeners.is_empty() && self.orders.is_empty() && self.voices.values().all(Voice::quiet)
    }

    /// 眠っているスレッドを起こすことができたか (起こすなら真。呼ぶ側が起こす)。
    pub fn poke(&mut self, now: Time) -> bool {
        if !self.asleep || self.halted || self.clock.is_none() || self.quiet() {
            return false;
        }
        self.realign(now);
        self.asleep = false;
        true
    }

    /// 次の拍を、`now` より後の初めの拍にする。番号は戻らない。
    fn resume(&mut self, now: Time) {
        let quantum = self.quantum;
        if let Some(clock) = &mut self.clock {
            let reached = quantum.reached(Elapsed(now.0.saturating_sub(clock.start.0)));
            clock.next = clock.next.max(PassNumber(reached.0.saturating_add(1)));
        }
    }

    /// 眠っていれば、眠っていた間の、見えることも鳴らすことも無い拍を済ませる。
    fn realign(&mut self, now: Time) {
        if self.asleep && !self.halted {
            let before = self.clock;
            self.resume(now);
            if self.clock != before {
                for voice in self.voices.values_mut() {
                    voice.finish_turn();
                }
            }
        }
    }

    /// 声を変える前に、眠っていた間の拍を済ませる。
    fn catch_up(&mut self, now: Time) {
        self.realign(now);
    }

    /// エンジンを始める (StartEngine)。
    pub fn start(&mut self, now: Time) {
        if std::mem::replace(&mut self.halted, false) {
            self.resume(now);
        }
    }

    /// エンジンを止める (StopEngine)。拍の途中では呼ばない。
    pub fn stop(&mut self, now: Time) {
        if !self.halted {
            self.realign(now);
            self.halted = true;
        }
    }

    /// 拍の間にすること。時刻の来た拍は始める。
    pub fn idle(&mut self, now: Time) -> Idle {
        let due = self.clock.filter(|_| !self.halted && !self.quiet()).map(|clock| Time(clock.start.0.saturating_add(self.quantum.starts(clock.next).0)));
        match due {
            Some(_) if self.asleep => {
                // 起こされた: 眠っていた間の拍は飛ばす。
                self.realign(now);
                self.asleep = false;
                Idle::Ready
            }
            Some(due) if due <= now => {
                if let Some(clock) = &mut self.clock {
                    clock.next = PassNumber(clock.next.0.saturating_add(1));
                }
                self.pass = Some(Pass::new(self.listeners.clone()));
                Idle::Ready
            }
            Some(due) => Idle::Until(due),
            None => {
                self.asleep = true;
                Idle::Sleep
            }
        }
    }

    /// GetPerformanceData の数える声の数。
    #[must_use]
    pub fn census(&self) -> Census {
        let mut census = Census::default();
        let mut fed: Vec<VoiceId> = Vec::new();
        for voice in self.voices.values() {
            let Some(source) = voice.source() else { continue };
            census.sources = census.sources.saturating_add(1);
            if source.running && source.queue.queued() != 0 {
                census.active = census.active.saturating_add(1);
                census.matrices = census.matrices.saturating_add(voice.sends.len());
                fed.extend(voice.sends.iter().map(|send| send.to));
            }
        }
        let mut at = 0;
        while let Some(next) = fed.get(at).copied() {
            for to in self.voices.get(&next).into_iter().flat_map(|voice| voice.sends.iter().map(|send| send.to)) {
                if !fed.contains(&to) {
                    fed.push(to);
                }
            }
            at = at.saturating_add(1);
        }
        fed.sort_unstable();
        fed.dedup();
        for voice in fed.iter().filter_map(|voice| self.voices.get(voice)) {
            if matches!(voice.kind, Kind::Submix { .. }) {
                census.submixes = census.submixes.saturating_add(1);
                census.matrices = census.matrices.saturating_add(voice.sends.len());
            }
        }
        let rate = self.master.and_then(|master| self.voices.get(&master)).map(Voice::rate);
        census.latency = rate.map(|rate| self.quantum.frames(rate)).absent(Absent::Unset, Frames(0));
        census
    }
}

/// チャンネルごとの音量 `levels` に `volume` を掛けたもの。
fn scaled(levels: &[f32], volume: f32) -> Vec<f32> {
    levels.iter().map(|level| level * volume).collect()
}

/// 同じビットの列か (Windows は同じ値の頼みを捨てる)。
fn same(one: &[f32], two: &[f32]) -> bool {
    one.len() == two.len() && one.iter().zip(two).all(|(one, two)| one.to_bits() == two.to_bits())
}
