//! 長い範囲が読めるかの確かめ。

use super::{CHUNK, CHUNK_LEN, Guest, Va};
use crate::step::Halt;

impl Guest<'_> {
    /// `at` から `len` バイトが全て読めるか確かめる (読んだ内容は持たないので、長い範囲でも記憶を使わない)。
    ///
    /// # 契約
    /// - 後: 全て読めれば `Ok`、読めない番地があればその失敗 @test(a_range_is_readable_only_when_every_byte_is)
    ///
    /// # Errors
    /// 読めない番地。
    pub fn readable(&mut self, at: Va, len: usize) -> Result<(), Halt> {
        let mut chunk = vec![0; len.min(CHUNK)];
        let mut next = at.get();
        let mut left = len;
        while left > 0 {
            let take = left.min(CHUNK);
            let part = chunk.get_mut(..take).ok_or(Halt::Broken(sake_core::end::Broken::State("読む範囲の区切り")))?;
            self.read_into(Va::new(next), part)?;
            left = left.saturating_sub(take);
            next = next.wrapping_add(CHUNK_LEN);
        }
        Ok(())
    }
}
