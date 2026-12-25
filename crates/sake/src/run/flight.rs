//! ホストへ出している記憶域の要求。

use sake_save::Save;

use crate::guest::len64;
use crate::host::Transfer;

/// ホストへ出している要求。記憶域の転送は要求より短く終わることがあり (POSIX の read と同じ)、
/// その場合は続きを出す。Windows のファイルへの同期の読み書きは、終端 (または失敗) まで
/// 要求の全体を転送するからである。
#[derive(Debug, Save)]
pub(super) struct InFlight {
    #[save(1)]
    pub(super) transfer: Transfer,
    /// いま出している転送の番号。
    #[save(2)]
    pub(super) part: u32,
    /// 転送し終えたバイト数。
    #[save(3)]
    pub(super) done: u64,
    /// 読んだ内容。
    #[save(4)]
    pub(super) data: Vec<u8>,
    /// 取消を求められた。続きは出さない。
    #[save(5)]
    pub(super) cancel: bool,
}

impl InFlight {
    /// 転送全体のバイト数 (読みは求めた長さ、書きはデータの長さ、長さを変える要求は 0)。
    pub(super) fn total(&self) -> u64 {
        match &self.transfer {
            Transfer::Read { len, .. } => u64::from(*len),
            Transfer::Write { data, .. } => len64(data.bytes().len()),
            Transfer::Resize { .. } => 0,
        }
    }

    /// 転送し終えた部分の後の続き。
    pub(super) fn rest(&self) -> Option<Transfer> {
        self.transfer.after(self.done)
    }
}
