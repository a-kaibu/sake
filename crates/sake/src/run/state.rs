//! 実行の途中の状態のうち、実行統括が持つもの。

use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use kome::{Instant, IoId};
use sake_save::Save;

use super::flight::InFlight;
use super::standing::Standing;
use crate::host::{Drawn, InputEvent};
use crate::win::Outgoing;

/// 実行統括の状態。どの欄も保存する ([`super::saved`])。ホスト、実行器、計測のように実行ごとに作り直すものは [`super::Runtime`] が持つ。
#[derive(Debug, Save)]
pub(super) struct State {
    /// 互換層が出し、まだホストへ出していない要求の中身。
    #[save(1)]
    pub(super) outgoing: BTreeMap<IoId, Outgoing>,
    /// ホストへ出している要求。
    #[save(2)]
    pub(super) in_flight: BTreeMap<IoId, InFlight>,
    /// 接続から渡され、まだ互換層へ渡していない入力 (届く時刻の順)。
    #[save(3)]
    pub(super) inputs: VecDeque<(Instant, InputEvent)>,
    /// 互換層が写して、まだホストへ知らせていない画素の数。
    #[save(4)]
    pub(super) drawn: Drawn,
    /// 実行した命令の数。
    #[save(5)]
    pub(super) steps: u64,
    /// 実行する命令の数の上限 ([`super::Options::step_limit`])。
    #[save(6)]
    pub(super) step_limit: u64,
    /// 最後に時計を読んで kome の時刻を進めたときの、実行した命令の数 ([`super::Runtime::advance_when_due`])。
    #[save(7)]
    pub(super) clock_steps: u64,
    /// 次の出来事を待たずに返した ([`super::Wait::Return`])。次に回すとき、まず時計を進める ([`super::Wait::Sleep`] で待った後と同じ順にする)。
    #[save(8)]
    pub(super) returned_idle: bool,
    /// ホストへ渡した出力のうち、続いているもの。
    #[save(9)]
    pub(super) standing: Standing,
}

impl State {
    /// 何も実行していない、命令の数の上限が `step_limit` の実行。
    pub(super) fn new(step_limit: u64) -> State {
        State {
            outgoing: BTreeMap::new(),
            in_flight: BTreeMap::new(),
            inputs: VecDeque::new(),
            drawn: Drawn::default(),
            steps: 0,
            step_limit,
            clock_steps: 0,
            returned_idle: false,
            standing: Standing::default(),
        }
    }
}
