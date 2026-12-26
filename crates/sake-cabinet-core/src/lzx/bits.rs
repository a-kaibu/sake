//! LZX のビットの流れ。16 ビットの語 (下位のバイトが先) を、語の上のビットから読む。

/// 枠一つ分の流れ。
use sake_num::{Absent, OrAbsent};

#[derive(Clone, Copy, Debug)]
pub(super) struct Bits<'d> {
    data: &'d [u8],
    /// まだ読んでいない初めのバイト。
    at: usize,
    /// 読み込んで使っていないビット (下から `count` 個)。
    held: u64,
    count: u32,
}

/// 流れの終わりの後で、語として読んでよい 0 の数 (最後の符号を見るのに要る分)。
const PAST: usize = 4;

impl<'d> Bits<'d> {
    pub(super) const fn new(data: &'d [u8]) -> Self {
        Self { data, at: 0, held: 0, count: 0 }
    }

    /// 次の `width` ビット (32 以下)。流れを使い切っていれば `None`。
    pub(super) fn take(&mut self, width: u32) -> Option<u32> {
        if width > 32 {
            return None;
        }
        while self.count < width {
            if self.at >= self.data.len().saturating_add(PAST) {
                return None;
            }
            let low = self.data.get(self.at).copied().absent(Absent::PastEnd, 0);
            let high = self.data.get(self.at.saturating_add(1)).copied().absent(Absent::PastEnd, 0);
            self.held = (self.held << 16) | u64::from(u16::from_le_bytes([low, high]));
            self.count = self.count.saturating_add(16);
            self.at = self.at.saturating_add(2);
        }
        self.count = self.count.checked_sub(width)?;
        let value = (self.held >> self.count) & 1_u64.checked_shl(width)?.checked_sub(1)?;
        u32::try_from(value).ok()
    }

    /// 32 ビットの値 (上の 16 ビットが先)。
    pub(super) fn long(&mut self) -> Option<u32> {
        self.take(32)
    }

    /// 無圧縮のブロックの前に、16 ビットの境目まで進む。境目にいれば 16 ビットを捨てる。
    pub(super) fn align(&mut self) -> Option<()> {
        if self.count == 0 {
            self.take(16)?;
        }
        let spare = self.count % 16;
        self.take(if spare == 0 { 0 } else { spare })?;
        // 読み込んだままの語は、生のバイトとして読み直す。
        self.at = self.at.checked_sub(usize::try_from(self.count / 8).ok()?)?;
        self.count = 0;
        Some(())
    }

    /// 続く `len` バイトをそのまま。
    pub(super) fn raw(&mut self, len: usize) -> Option<&'d [u8]> {
        let end = self.at.checked_add(len)?;
        let bytes = self.data.get(self.at..end)?;
        self.at = end;
        self.count = 0;
        Some(bytes)
    }

    /// 無圧縮のブロックの詰めのバイトを飛ばす。この枠に無ければ真 (次の枠の初めにある)。
    pub(super) const fn skip_pad(&mut self) -> bool {
        if self.at < self.data.len() {
            self.at = self.at.saturating_add(1);
            false
        } else {
            true
        }
    }
}
