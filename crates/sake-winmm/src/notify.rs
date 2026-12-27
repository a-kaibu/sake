//! 再生の知らせ先と、開いた波形の装置。

use sake_save::Save;
use std::collections::VecDeque;
use kome::{ObjectId, ThreadId};
use sake::win::args::{Handle, Hwnd};
use crate::device::Device;
use super::*;

/// 通知の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Notify {
    /// 通知しない (CALLBACK_NULL)。
    Nothing,
    /// イベントのハンドル (CALLBACK_EVENT)。知らせるときにイベントなら立てる。
    Event(Handle),
    /// ウィンドウへ投函する (CALLBACK_WINDOW)。
    Window(Hwnd),
    /// スレッドの番号へ投函する (CALLBACK_THREAD)。
    Thread(u32),
    /// 手続きを呼ぶ (CALLBACK_FUNCTION)。
    Function {
        /// 手続き。
        proc_addr: u32,
        /// 手続きへ渡す値。
        instance: u32,
    },
}

/// 開いた装置。
#[derive(Debug, Save)]
pub struct Wave {
    /// 仮想の装置。
    pub device: Device,
    /// 開いたときの先 (番号 0 か WAVE_MAPPER)。
    pub(super) route: waveinfo::Route,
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
