//! 装置の操作の後に呼び手がすること。装置を書き換える処理は、ホストとウィンドウとスレッドに触れる代わりにこれを順に返す。

use std::rc::Rc;

use kome::ObjectId;
use sake_host::Sound;
use sake_mpeg1::Frame;
use sake_winapi::args::Hwnd;

use crate::mci::Notice;

/// 装置の操作の後に呼び手がすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// ホストへ音の知らせを渡す。
    Sound(Sound),
    /// 再生の終わりを待つスレッドの印を立てる。
    Ended(ObjectId),
    /// ウィンドウへ MM_MCINOTIFY を届ける。
    Notify {
        /// 知らせを求めたウィンドウ。
        target: Hwnd,
        /// 理由。
        notice: Notice,
        /// 装置の番号。
        id: u32,
    },
    /// 映すウィンドウに絵を見せる。
    Picture {
        /// 映すウィンドウ。
        screen: Hwnd,
        /// 絵。
        picture: Rc<Frame>,
    },
    /// 映像と音のスレッドを起こす。
    Wake,
    /// 閉じた装置の、再生の終わりを待つ資源を手放す。
    Release(ObjectId),
}

/// [`Effect`] の並び。書いた順にする。
#[derive(Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct Effects(pub Vec<Effect>);

#[cfg(test)]
impl Effects {
    /// 並びの中の、ウィンドウへの知らせの理由。
    pub(crate) fn notices(&self) -> Vec<Notice> {
        self.0.iter().filter_map(|effect| if let Effect::Notify { notice, .. } = effect { Some(*notice) } else { None }).collect()
    }
}
