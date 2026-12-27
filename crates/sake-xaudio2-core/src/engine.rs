//! 一つのエンジンの状態と、アプリの頼みの扱い。拍の進みは [`crate::pass`]。
//!
//! ゲストの手続きを呼ぶ、標本を読む、音を渡す、待つ、は呼ぶ側が行う。ここは、次に何をするかを値で返す。
//!
//! 頼みがいつ効くかは、呼んだスレッドで決まる (guest/xaudiocross.golden)。鳴らすスレッドの知らせの中で頼んだ音量・開始・停止・掃き出し・
//! 流れの終わりは次の拍の始めに頼んだ順で行い、他の頼みはすぐ行う (比とフィルタと行列は声の次の番から効く)。他のスレッドの頼みは、
//! どれも次の拍の始めに頼んだ順で行う。止めたエンジンでは、どれもすぐ行う。

mod clock;
mod changes;
mod graph;
mod report;
pub use self::report::{Idle, SendsError, Sender, Target, Departing, Census};
pub(super) use self::report::{climbs};
mod change;
pub use self::change::{Change};
use self::change::{Deferred};
pub(super) use self::change::{Order};
use sake_ordered::BTreeMap;
use std::collections::VecDeque;
use std::num::NonZeroU32;

use sake_save::Save;

use crate::pass::Pass;
use crate::quantum::{PassNumber, Quantum};
use crate::voice::{Kind, Listener, Voice, VoiceId};

#[cfg(test)]
mod tests;

/// 仮想の時刻 (ナノ秒)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Time(pub u64);

impl Time {
    /// `earlier` から経ったナノ秒。
    ///
    /// # 契約
    /// - 後: 差。`earlier` の方が後なら 0 @test(time_passes_forward)
    #[must_use]
    pub const fn since(self, earlier: Time) -> u64 {
        self.0.saturating_sub(earlier.0)
    }
}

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
    Ticks,
    /// 止まる (XAUDIO2_STOP_ENGINE_WHEN_IDLE)。
    Stops,
}

/// 操作の組 (OperationSet)。0 (すぐ) ではない番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct OperationSet(pub NonZeroU32);

/// 拍の時計。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
struct Clock {
    /// 数え始めた時刻。
    start: Time,
    /// 次の拍の番号。
    next: PassNumber,
}

/// 一つのエンジン。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Engine {
    /// 拍の長さ。
    pub(crate) quantum: Quantum,
    /// 鳴っている声が無い間の振る舞い。
    idling: Idling,
    /// エンジンの知らせの受け手 (登録した順。同じものも二度)。
    listeners: Vec<Listener>,
    /// StopEngine で止めたか。
    halted: bool,
    /// 声。
    pub(crate) voices: BTreeMap<VoiceId, Voice>,
    /// 声を作った順。
    pub(crate) made: Vec<VoiceId>,
    /// 主の声。
    master: Option<VoiceId>,
    /// CommitChanges を待つ変更 (頼んだ順)。
    deferred: Vec<Deferred>,
    /// 次の拍の始めに行う変更 (頼んだ順)。
    pub(crate) orders: VecDeque<Order>,
    /// 主の声がある間の時計。
    clock: Option<Clock>,
    /// 行っている拍。
    pub(crate) pass: Option<Pass>,
    /// 鳴らすスレッドが、拍ですることができるまで眠っているか。
    asleep: bool,
    /// 無音でない標本を使ったことがあるか。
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
}

/// チャンネルごとの音量 `levels` に `volume` を掛けたもの。
fn scaled(levels: &[f32], volume: f32) -> Vec<f32> {
    levels.iter().map(|level| level * volume).collect()
}

/// 同じビットの列か (Windows は同じ値の頼みを捨てる)。
fn same(one: &[f32], two: &[f32]) -> bool {
    one.len() == two.len() && one.iter().zip(two).all(|(one, two)| one.to_bits() == two.to_bits())
}
