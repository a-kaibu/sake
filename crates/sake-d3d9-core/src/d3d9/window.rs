//! ゲストのメモリに在るバッファの中の、読む範囲。
//!
//! 長さを越える範囲 (描けない描画) と、番地が 32 ビットに収まらない範囲 (在りえない状態) を分けて拒む。

/// ゲストのメモリに在るバッファ。
#[derive(Clone, Copy, Debug)]
pub struct Held {
    /// 始まりの番地。
    pub base: u32,
    /// バイト数。
    pub length: u32,
}

/// バッファの中の並び: `offset` バイト先から `stride` バイトごとに並ぶ要素の、`start` 番から `count` 個。
#[derive(Clone, Copy, Debug)]
pub struct Run {
    /// 並びの始まる、バッファの中の位置。
    pub offset: u32,
    /// 初めに読む要素の番号。
    pub start: u32,
    /// 要素の数。
    pub count: u32,
    /// 要素一つのバイト数。
    pub stride: u32,
}

/// ゲストのメモリの続きのバイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// 始まりの番地。
    pub from: u32,
    /// バイト数。
    pub bytes: u32,
}

/// 範囲の無い理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss {
    /// バッファの外か、バイト数が 32 ビットに収まらない。
    Outside,
    /// 番地が 32 ビットに収まらない。
    Address,
}

impl Run {
    /// 読む要素のバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 個数かける一つの大きさ @test(a_window_stays_in_the_buffer)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
    #[must_use]
    pub const fn bytes(self) -> Option<u32> {
        self.count.checked_mul(self.stride)
    }
}

impl Held {
    /// 並び `run` の読む範囲。
    ///
    /// # 契約
    /// - 拒む: 終わりがバッファの外なら [`Miss::Outside`]、番地が収まらなければ [`Miss::Address`]
    /// - 後: `offset + start * stride` バイト先からの `count * stride` バイト @test(a_window_stays_in_the_buffer)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
    pub fn window(self, run: Run) -> Result<Window, Miss> {
        let skip = run.start.checked_mul(run.stride).and_then(|skip| skip.checked_add(run.offset)).ok_or(Miss::Outside)?;
        let bytes = run.bytes().ok_or(Miss::Outside)?;
        if skip.checked_add(bytes).is_none_or(|end| end > self.length) {
            return Err(Miss::Outside);
        }
        let from = self.base.checked_add(skip).ok_or(Miss::Address)?;
        Ok(Window { from, bytes })
    }

    /// `offset` バイト先から終わりまで。
    ///
    /// # 契約
    /// - 拒む: `offset` がバッファの外なら [`Miss::Outside`]、番地が収まらなければ [`Miss::Address`]
    /// - 後: 残りの全て @test(a_window_stays_in_the_buffer)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (収まらなければ拒む)
    pub fn after(self, offset: u32) -> Result<Window, Miss> {
        let bytes = self.length.checked_sub(offset).ok_or(Miss::Outside)?;
        let from = self.base.checked_add(offset).ok_or(Miss::Address)?;
        Ok(Window { from, bytes })
    }
}

#[cfg(test)]
mod tests {
    use super::{Held, Miss, Run, Window};
    use proptest::prelude::{Strategy, any, prop_assert_eq, prop_oneof, proptest};

    /// 小さい数か、32 ビットの端の近く。
    fn size() -> impl Strategy<Value = u32> {
        prop_oneof![0u32..200, (u32::MAX - 200)..=u32::MAX, any::<u32>()]
    }

    /// 64 ビットで数えた範囲。
    fn wide(base: u32, length: u32, skip: u64, bytes: u64) -> Result<Window, Miss> {
        let from = u64::from(base).saturating_add(skip);
        if bytes > u64::from(u32::MAX) || skip.saturating_add(bytes) > u64::from(length) {
            return Err(Miss::Outside);
        }
        let narrow = |value: u64| u32::try_from(value).map_err(|_| Miss::Address);
        Ok(Window { from: narrow(from)?, bytes: narrow(bytes)? })
    }

    proptest! {
        /// 範囲はバッファの中だけで、64 ビットで数えたものと同じ。
        #[test]
        fn a_window_stays_in_the_buffer(base in size(), length in size(), offset in size(), start in size(), count in size(), stride in size()) {
            let held = Held { base, length };
            let run = Run { offset, start, count, stride };
            let skip = u64::from(start).saturating_mul(u64::from(stride)).saturating_add(u64::from(offset));
            let bytes = u64::from(count).saturating_mul(u64::from(stride));
            prop_assert_eq!(run.bytes(), u32::try_from(bytes).ok());
            prop_assert_eq!(held.window(run), wide(base, length, skip, bytes));
            let rest = u64::from(length).checked_sub(u64::from(offset)).ok_or(Miss::Outside);
            prop_assert_eq!(held.after(offset), rest.and_then(|rest| wide(base, length, u64::from(offset), rest)));
        }
    }
}
