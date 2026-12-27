//! ソース声の形式、周波数の比と待ち行列。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_save::Save;
use crate::format::Format;
use crate::pace::{Pace, Position};
use crate::queue::SourceQueue;
use crate::resample::{History, Input};
use crate::units::{Frames, Ratio};
use super::*;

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
    pub(super) held: Vec<f32>,
    /// この拍の進みと、初めの位置。
    #[save(10, absent = None)]
    pub(crate) course: Option<Course>,
    /// 周波数の変換が読む、直前の標本。
    #[save(11, absent = History::default())]
    pub(super) history: History,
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
    pub(super) fn convert(&mut self, served: Frames, pace: Pace, from: Position) {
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
