//! 再生の知らせ先と、開いた波形の装置。

use sake_save::Save;
use std::collections::VecDeque;
use kome::{ObjectId, ThreadId};
use sake::win::args::Hwnd;
use crate::device::Device;
use super::*;

/// 通知の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Notify {
    /// 通知しない (CALLBACK_NULL)。
    #[save(1)]
    Nothing,
    /// イベントを知らせる (CALLBACK_EVENT)。
    #[save(2)]
    Event(#[save(1)] ObjectId),
    /// ウィンドウへ投函する (CALLBACK_WINDOW)。
    #[save(3)]
    Window(#[save(1)] Hwnd),
    /// 手続きを呼ぶ (CALLBACK_FUNCTION)。
    #[save(4)]
    Function {
        /// 手続き。
        #[save(1)]
        proc_addr: u32,
        /// 手続きへ渡す値。
        #[save(2)]
        instance: u32,
    },
}

/// 開いた装置。
#[derive(Debug, Save)]
pub struct Wave {
    /// 仮想の装置。
    #[save(1)]
    pub device: Device,
    /// 開いたときの先 (番号 0 か WAVE_MAPPER)。
    #[save(2)]
    pub(super) route: waveinfo::Route,
    /// 通知の仕方。
    #[save(3)]
    pub notify: Notify,
    /// 通知のスレッド。
    #[save(4)]
    pub service: ThreadId,
    /// 通知のスレッドを起こす資源。
    #[save(5)]
    pub wake: ObjectId,
    /// 通知のスレッドが呼ぶ手続きの引数 (メッセージ、param1)。呼ぶ順。
    #[save(6)]
    pub calls: VecDeque<(u32, u32)>,
    /// 閉じた (通知のスレッドは手続きから戻ったら終わる)。
    #[save(7)]
    pub closed: bool,
}
