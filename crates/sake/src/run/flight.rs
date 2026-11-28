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
    pub(super) fn total(&self) -> u64 {
        match &self.transfer {
            Transfer::Read { len, .. } => u64::from(*len),
            Transfer::Write { data, .. } => len64(data.len()),
        }
    }

    /// 転送し終えた部分の後の続き。
    pub(super) fn rest(&self) -> Option<Transfer> {
        match &self.transfer {
            Transfer::Read { file, offset, len } => Some(Transfer::Read {
                file: *file,
                offset: offset.checked_add(self.done)?,
                len: len.checked_sub(u32::try_from(self.done).ok()?)?,
            }),
            Transfer::Write { file, offset, data } => Some(Transfer::Write {
                file: *file,
                offset: offset.checked_add(self.done)?,
                data: data.get(usize::try_from(self.done).ok()?..)?.to_vec(),
            }),
        }
    }
}
