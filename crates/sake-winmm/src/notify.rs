//! 再生の知らせ先と、開いた波形の装置。

use sake_save::Save;
use std::collections::VecDeque;
use kome::{ObjectId, ThreadId};
pub use sake_winmm_core::wave::open::Notify;
use crate::device::Device;
use sake_winmm_core::wave::open::Route;

/// 開いた装置。
#[derive(Debug, Save)]
pub struct Wave {
    /// 仮想の装置。
    pub device: Device,
    /// 開いたときの先 (番号 0 か WAVE_MAPPER)。
    pub(super) route: Route,
    /// 通知の仕方。
    pub notify: Notify,
    /// 通知のスレッド。
    pub service: ThreadId,
    /// 通知のスレッドを起こす資源。
    pub wake: ObjectId,
    /// 通知のスレッドが呼ぶ手続きの引数 (メッセージ、param1)。呼ぶ順。
    pub calls: VecDeque<(u32, u32)>,
    /// 閉じた (通知のスレッドは手続きから戻ったら終わる)。
    pub closed: bool,
}
