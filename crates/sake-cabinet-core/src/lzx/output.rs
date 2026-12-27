//! 伸張した byte の書き出しと x86 の呼び出し番地の戻し。

use sake_num::{Absent, OrAbsent};
use super::{Lzx, TRANSLATED_FRAMES};

impl Lzx {
    /// 一バイトを窓と出力に足す。
    pub(super) fn put(&mut self, plain: &mut Vec<u8>, byte: u8) -> Option<()> {
        let size = u64::try_from(self.window.len()).ok()?;
        let at = usize::try_from(self.made.checked_rem(size)?).ok()?;
        *self.window.get_mut(at)? = byte;
        self.made = self.made.wrapping_add(1);
        plain.push(byte);
        Some(())
    }

    /// E8 の呼び出しの絶対の宛先を、相対の宛先に戻す。窓は訳す前のまま持つ。
    pub(super) fn translate(&self, plain: &mut [u8]) -> Option<()> {
        let file = self.translation.map(u32::cast_signed).absent(Absent::Unset, 0);
        let Some(last) = plain.len().checked_sub(10).filter(|_| file != 0 && self.frames < TRANSLATED_FRAMES) else {
            return Some(());
        };
        // この枠の初めの、まとまりの中の位置。
        let start = i32::try_from(self.made.checked_sub(u64::try_from(plain.len()).ok()?)?).ok()?;
        let mut at = 0_usize;
        while at < last {
            if plain.get(at) != Some(&0xE8) {
                at = at.checked_add(1)?;
                continue;
            }
            let here = start.checked_add(i32::try_from(at).ok()?)?;
            let target = plain.get_mut(at.checked_add(1)?..at.checked_add(5)?)?.first_chunk_mut::<4>()?;
            let absolute = i32::from_le_bytes(*target);
            if absolute >= here.checked_neg()? && absolute < file {
                let relative = if absolute >= 0 { absolute.wrapping_sub(here) } else { absolute.wrapping_add(file) };
                *target = relative.to_le_bytes();
            }
            at = at.checked_add(5)?;
        }
        Some(())
    }
}
