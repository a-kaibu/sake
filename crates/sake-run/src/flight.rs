//! ホストへ出している記憶域の要求。

use sake_save::Save;

use sake_mem::guest::len64;
use sake_host::Transfer;

/// ホストへ出している要求。記憶域の転送は要求より短く終わることがあり (POSIX の read と同じ)、
/// その場合は続きを出す。Windows のファイルへの同期の読み書きは、終端 (または失敗) まで
/// 要求の全体を転送するからである。
#[derive(Debug, Save)]
pub struct InFlight {
    /// 転送。
    #[save(1)]
    pub transfer: Transfer,
    /// いま出している転送の番号。
    #[save(2)]
    pub part: u32,
    /// 転送し終えたバイト数。
    #[save(3)]
    pub done: u64,
    /// 読んだ内容。
    #[save(4)]
    pub data: Vec<u8>,
    /// 取消を求められた。続きは出さない。
    #[save(5)]
    pub cancel: bool,
}

impl InFlight {
    /// 転送全体のバイト数 (読みは求めた長さ、書きはデータの長さ、長さを変える要求は 0)。
    #[must_use]
    pub fn total(&self) -> u64 {
        match &self.transfer {
            Transfer::Read { len, .. } => u64::from(*len),
            Transfer::Write { data, .. } => len64(data.bytes().len()),
            Transfer::Resize { .. } => 0,
        }
    }

    /// 転送し終えた部分の後の続き。
    #[must_use]
    pub fn rest(&self) -> Option<Transfer> {
        self.transfer.after(self.done)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_host::{FileToken, Payload, Transfer};

    use super::InFlight;

    proptest! {
        /// 運ぶ合計は頼んだバイトの数で、済んだ分を除いた残りの要求が運ぶ数と足して合計になる。
        #[test]
        fn what_is_done_and_what_is_left_make_the_total(bytes in prop::collection::vec(any::<u8>(), 0..64), len in 0u32..1000, offset in 0u64..1000, kind in 0u8..3, done in 0u64..64) {
            let file = FileToken(1);
            let (transfer, total) = match kind {
                0 => (Transfer::Read { file, offset, len }, u64::from(len)),
                1 => (Transfer::Write { file, offset, data: Payload::new(bytes.clone()) }, u64::try_from(bytes.len())?),
                _ => (Transfer::Resize { file, len: offset }, 0),
            };
            let flight = |transfer, done| InFlight { transfer, part: 0, done, data: Vec::new(), cancel: false };
            let whole = flight(transfer, done);
            prop_assert_eq!(whole.total(), total);
            match whole.rest() {
                Some(rest) => prop_assert_eq!(flight(rest, 0).total().saturating_add(done), total),
                None => prop_assert!(done > total),
            }
        }
    }
}
