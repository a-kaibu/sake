//! 下の桁から詰めるビットの並び。PNG の圧縮と GIF の圧縮が書く。

use sake_save::Save;

/// 下の桁から詰めるビットの並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) struct Bits {
    out: Vec<u8>,
    held: u64,
    count: u32,
}

impl Bits {
    pub(crate) const fn after(out: Vec<u8>) -> Self {
        Bits { out, held: 0, count: 0 }
    }

    /// `value` の下の `count` ビットを足す。
    pub(crate) fn put(&mut self, value: u32, count: u32) {
        self.held |= u64::from(value) << self.count;
        self.count = self.count.saturating_add(count);
        while self.count >= 8 {
            let [low, ..] = self.held.to_le_bytes();
            self.out.push(low);
            self.held >>= 8;
            self.count = self.count.saturating_sub(8);
        }
    }

    pub(crate) fn align(&mut self) {
        if self.count > 0 {
            self.put(0, 8_u32.saturating_sub(self.count));
        }
    }

    /// 区切りに揃えた後に一バイト足す。
    pub(crate) fn byte(&mut self, value: u8) {
        self.put(u32::from(value), 8);
    }

    /// 詰め終えたバイト。
    pub(crate) const fn output(&mut self) -> &mut Vec<u8> {
        &mut self.out
    }
}
