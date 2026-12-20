//! ホストへ出している記憶域の要求。

use crate::guest::len64;
use crate::host::Transfer;

/// ホストへ出している要求。記憶域の転送は要求より短く終わることがあり (POSIX の read と同じ)、
/// その場合は続きを出す。Windows のファイルへの同期の読み書きは、終端 (または失敗) まで
/// 要求の全体を転送するからである。
#[derive(Debug)]
pub(super) struct InFlight {
    pub(super) transfer: Transfer,
    /// いま出している転送の番号。
    pub(super) part: u32,
    /// 転送し終えたバイト数。
    pub(super) done: u64,
    /// 読んだ内容。
    pub(super) data: Vec<u8>,
    /// 取消を求められた。続きは出さない。
    pub(super) cancel: bool,
}

impl InFlight {
    /// # 契約
    /// - 後: 転送全体のバイト数 (読みは求めた長さ、書きはデータの長さ、長さを変える要求は 0)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub(super) fn total(&self) -> u64 {
        match &self.transfer {
            Transfer::Read { len, .. } => u64::from(*len),
            Transfer::Write { data, .. } => len64(data.bytes().len()),
            Transfer::Resize { .. } => 0,
        }
    }

    /// 転送し終えた部分の後の続き。
    ///
    /// # 契約
    /// - 拒む: 転送し終えていれば `None`
    /// - 後: 転送し終えた部分 (`done` バイト) の後の続き
    pub(super) fn rest(&self) -> Option<Transfer> {
        self.transfer.after(self.done)
    }
}
