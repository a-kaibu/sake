//! 開いた波形の装置と、その表。

use std::collections::VecDeque;

use kome::{ObjectId, ThreadId};
use sake_save::Save;
use sake_winapi::word::Word;

use super::open::{Notify, Route};
use super::queue::Device;
use crate::waveinfo::Opening;

/// 開いた装置。
#[derive(Debug, Save)]
pub struct Wave {
    /// 仮想の装置。
    pub device: Device,
    /// 開いたときの先 (番号 0 か WAVE_MAPPER)。
    pub route: Route,
    /// 通知の仕方。
    pub notify: Notify,
    /// プログラムの番地の幅 (WAVEHDR の形が決まる)。
    pub width: Word,
    /// 通知のスレッド。
    pub service: ThreadId,
    /// 通知のスレッドを起こす資源。
    pub wake: ObjectId,
    /// 通知のスレッドが呼ぶ手続きの引数 (メッセージ、param1)。呼ぶ順。
    pub calls: VecDeque<(u32, u32)>,
    /// 閉じた (通知のスレッドは手続きから戻ったら終わる)。
    pub closed: bool,
}

impl Opening for Wave {
    fn route(&self) -> Option<Route> {
        (!self.closed).then_some(self.route)
    }
}
