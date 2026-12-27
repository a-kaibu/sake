//! 読み込んだ音楽の再生の状態と、時計から決まる答え。
//!
//! 規則は Windows 実機 (docs/measured/quartz.md)。終わりまで鳴っても状態は再生中のままで、終わりの知らせは一度の再生に一度だけ
//! 受け取れる。途中の停止は頭に戻り、終わった後の停止は終わりに留まる (続く再生はすぐに終わる)。一時停止は今の所で待つ。

use sake_quartz_core::time::Running;
use sake_save::Save;
use kome::{Duration, Instant};

#[cfg(kani)]
mod proofs;

/// グラフの動き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Motion {
    /// 止まっている。次は `from` から鳴る。
    #[save(1)]
    Stopped {
        /// 音楽の時刻。
        #[save(1)]
        from: Duration,
    },
    /// 一時停止している。次は `from` から鳴る。
    #[save(2)]
    Paused {
        /// 音楽の時刻。
        #[save(1)]
        from: Duration,
    },
    /// 鳴っている。`anchor` の時刻に、音楽の時刻が `from` だった。
    #[save(3)]
    Running {
        /// 鳴り始めた時刻。
        #[save(1)]
        anchor: Instant,
        /// そのときの音楽の時刻。
        #[save(2)]
        from: Duration,
        /// 終わりの知らせを受け取ったか。
        #[save(3)]
        told: bool,
    },
}

/// FILTER_STATE。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FilterState {
    /// State_Stopped。
    Stopped,
    /// State_Paused。
    Paused,
    /// State_Running。
    Running,
}

/// 動きを変える前の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Left {
    /// 前の状態。
    pub(super) state: FilterState,
    /// 鳴っている途中だったか (ホストの音を止める)。
    pub(super) sounding: bool,
}

/// 終わりの待ちの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Completion {
    /// 再生中でないか、知らせを受け取り済み。
    Wrong,
    /// 終わっている。
    Reached,
    /// この時刻に終わる。
    Due(Instant),
}

/// 一つの音楽の再生。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Playback {
    /// 終わりの時刻。
    #[save(1)]
    length: Duration,
    /// 動き。
    #[save(2)]
    motion: Motion,
}

impl Playback {
    /// 頭で止まっている、長さ `length` の再生。
    ///
    /// # 契約
    /// - 後: 頭で止まっている @kani(midi_playback_steps)
    pub(super) const fn new(length: Duration) -> Playback {
        Playback { length, motion: Motion::Stopped { from: Duration::from_nanos(0) } }
    }

    /// 時刻 `anchor` に音楽の時刻 `from` から鳴り始めた再生。
    const fn running(&self, anchor: Instant, from: Duration) -> Running {
        Running { anchor: anchor.nanos(), from: from.nanos(), length: self.length.nanos() }
    }

    /// 時刻 `now` の音楽の時刻 (終わりを超えない)。
    ///
    /// # 契約
    /// - 後: 鳴っていれば鳴り始めてからの経過を足し、終わりで止まる @kani(midi_playback_steps) @test(a_playback_follows_the_measured_steps)
    fn position(&self, now: Instant) -> Duration {
        match self.motion {
            Motion::Stopped { from } | Motion::Paused { from } => from,
            Motion::Running { anchor, from, told: _ } => Duration::from_nanos(self.running(anchor, from).position(now.nanos())),
        }
    }

    /// 今の状態。
    ///
    /// # 契約
    /// - 後: 終わりまで鳴った後も `Running` @kani(midi_playback_steps)
    pub(super) const fn state(&self) -> FilterState {
        match self.motion {
            Motion::Stopped { .. } => FilterState::Stopped,
            Motion::Paused { .. } => FilterState::Paused,
            Motion::Running { .. } => FilterState::Running,
        }
    }

    /// 時刻 `now` の状態と、鳴っている途中か。
    ///
    /// # 契約
    /// - 後: 鳴っている途中なのは、再生中で終わりに着いていないときだけ @kani(midi_playback_steps)
    pub(super) fn left(&self, now: Instant) -> Left {
        let state = self.state();
        Left { state, sounding: state == FilterState::Running && self.position(now) < self.length }
    }

    /// 時刻 `now` に再生を始める。
    ///
    /// # 契約
    /// - 後: 再生中なら何も変えない。他は次に鳴る所から鳴り、終わりの知らせを受け取っていない。前の状態と、鳴り始める所を返す (再生中だったなら `None`) @kani(midi_playback_steps) @test(a_playback_follows_the_measured_steps)
    /// - 変える: self.motion
    pub(super) const fn run(&mut self, now: Instant) -> (FilterState, Option<Duration>) {
        let before = self.state();
        let from = match self.motion {
            Motion::Running { .. } => return (before, None),
            Motion::Stopped { from } | Motion::Paused { from } => from,
        };
        self.motion = Motion::Running { anchor: now, from, told: false };
        (before, Some(from))
    }

    /// 時刻 `now` に一時停止する。
    ///
    /// # 契約
    /// - 後: 今の所で一時停止する。前の状態を返す @kani(midi_playback_steps) @test(a_playback_follows_the_measured_steps)
    /// - 変える: self.motion
    pub(super) fn pause(&mut self, now: Instant) -> Left {
        let before = self.left(now);
        self.motion = Motion::Paused { from: self.position(now) };
        before
    }

    /// 時刻 `now` に止める。
    ///
    /// # 契約
    /// - 後: 終わりに着いていれば終わりで、他は頭で止まる。前の状態を返す @kani(midi_playback_steps) @test(a_playback_follows_the_measured_steps)
    /// - 変える: self.motion
    pub(super) fn stop(&mut self, now: Instant) -> Left {
        let before = self.left(now);
        let at = self.position(now);
        let from = if at == self.length { at } else { Duration::from_nanos(0) };
        self.motion = Motion::Stopped { from };
        before
    }

    /// 終わりの知らせがまだ受け取られていなければ、終わりの時刻。再生中でないか受け取り済みなら `None`。
    pub(super) const fn due(&self) -> Option<Instant> {
        let Motion::Running { anchor, from, told: false } = self.motion else { return None };
        Some(Instant::from_nanos(self.running(anchor, from).end()))
    }

    /// 時刻 `now` に終わりの知らせを確かめる。
    ///
    /// # 契約
    /// - 後: 再生中で受け取っていなければ、着いていれば `Reached` で受け取ったと覚え、他は終わりの時刻の `Due`。再生中でないか受け取り済みなら `Wrong` で何も変えない @kani(midi_playback_steps) @test(a_playback_follows_the_measured_steps)
    /// - 変える: self.motion
    pub(super) fn completion(&mut self, now: Instant) -> Completion {
        let Motion::Running { anchor, from, told: false } = self.motion else { return Completion::Wrong };
        if self.position(now) < self.length {
            return Completion::Due(Instant::from_nanos(self.running(anchor, from).end()));
        }
        self.motion = Motion::Running { anchor, from, told: true };
        Completion::Reached
    }
}

#[cfg(test)]
mod tests {
    use super::{Completion, FilterState, Playback};
    use kome::{Duration, Instant};

    /// 測った順 (停止・一時停止・終わりの後) の答え。
    #[test]
    fn a_playback_follows_the_measured_steps() {
        let at = Instant::from_nanos;
        let zero = Duration::from_nanos(0);
        let mut song = Playback::new(Duration::from_nanos(600));
        assert_eq!((song.state(), song.completion(at(5))), (FilterState::Stopped, Completion::Wrong));
        assert_eq!(song.run(at(10)), (FilterState::Stopped, Some(zero)));
        assert_eq!(song.completion(at(300)), Completion::Due(at(610)));
        // 途中の停止は頭に戻る。
        assert!(song.stop(at(310)).sounding);
        assert_eq!(song.run(at(1000)), (FilterState::Stopped, Some(zero)));
        // 一時停止は今の所から続く。
        assert!(song.pause(at(1300)).sounding);
        assert_eq!((song.state(), song.completion(at(1400))), (FilterState::Paused, Completion::Wrong));
        assert_eq!(song.run(at(2000)), (FilterState::Paused, Some(Duration::from_nanos(300))));
        assert_eq!(song.completion(at(2299)), Completion::Due(at(2300)));
        // 終わりの知らせは一度だけで、再生中のまま。
        assert_eq!((song.completion(at(2300)), song.completion(at(2300))), (Completion::Reached, Completion::Wrong));
        assert_eq!((song.state(), song.run(at(2400))), (FilterState::Running, (FilterState::Running, None)));
        assert_eq!(song.completion(at(2400)), Completion::Wrong);
        // 終わった後の停止と一時停止は、続く再生がすぐに終わる。
        assert!(!song.stop(at(2500)).sounding);
        assert_eq!(song.run(at(2600)), (FilterState::Stopped, Some(Duration::from_nanos(600))));
        assert_eq!(song.completion(at(2600)), Completion::Reached);
        assert!(!song.pause(at(2700)).sounding);
        song.run(at(2800));
        assert_eq!(song.completion(at(2800)), Completion::Reached);
    }
}
