//! 方法がホストに頼む、再生の出力と通知の処理。

use smallvec::SmallVec;
use sake_winapi::step::Ask;

/// ホストの出力と通知のスレッドに頼むこと。番地はバッファのオブジェクト。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Playback {
    /// 並んだバッファの再生中の出力を今の時刻まで進める。
    Advance(SmallVec<[u32; 2]>),
    /// 出力を今の時刻まで進め、越えた通知を合図する。再生の起点を変える前に頼む。
    Sync(u32),
    /// 再生を始めた: 出力を開き、通知を確かめ、出力があれば通知のスレッドを起こして作り、無ければ起こすだけ。
    Started(u32),
    /// 再生を止めた: 出力を閉じ、鳴っていたなら停止の通知を合図し、通知のスレッドを起こす。
    Stopped {
        /// バッファ。
        target: u32,
        /// 止めるまで鳴っていたか。
        was_playing: bool,
    },
    /// 位置を移した: 越えた通知を合図し、通知のスレッドを起こす。
    Moved {
        /// バッファ。
        target: u32,
        /// 移す前の位置。
        from: u32,
        /// 移した先。
        to: u32,
    },
    /// 周波数を変えた: 出力を開き直し、通知のスレッドを起こす。
    Reopen(u32),
    /// 通知のスレッドを起こす。
    Poke(u32),
}

impl Ask for Playback {
    type Reply = ();
}
