//! 証明書の表の三つの歩き方。

use sake_num::{Absent, OrAbsent as _};
use sake_pe::u32_at;

use super::{COPIED, Entry, Enumerated, HEADER, Image, Wanted, aligned};

/// 位置 `at` の項目の後の項目の位置。
pub(super) fn following(at: usize, length: u32) -> Option<usize> {
    let end = at.checked_add(usize::try_from(length).ok()?)?;
    aligned(end)
}

/// 位置 `at` の項目の長さ。ファイルの終わりより先のバイトは 0。
pub(super) fn partial_length(file: &[u8], at: usize) -> u32 {
    let mut bytes = [0; 4];
    for (into, from) in bytes.iter_mut().zip(file.iter().skip(at)) {
        *into = *from;
    }
    u32::from_le_bytes(bytes)
}

impl Image<'_> {
    /// `wanted` の型の項目を数える。
    ///
    /// # 契約
    /// - 後: 8 バイトに満たない表は 0 個、ファイルの終わりで終わらない表は `Trailing`、他は 8 の倍数の位置から読んだ項目の番号。ファイルより長い表・長さ 0・8 バイトに満たない残り・32 ビットを超える位置は `Broken` @test(walks_agree_with_the_model)
    #[must_use]
    pub fn enumerate(&self, wanted: Wanted) -> Enumerated {
        if wanted == Wanted::Refused {
            return Enumerated::Refused;
        }
        if self.size < HEADER {
            return Enumerated::Counted(Vec::new());
        }
        let Some(end) = self.end().filter(|end| *end >= self.file.len()) else { return Enumerated::Trailing };
        let mut listed = Vec::new();
        // ファイルより長い表は、何も並べずに壊れた表とする。
        let Some(base) = aligned(self.start).filter(|_| end == self.file.len()) else { return Enumerated::Broken(listed) };
        let mut at = base;
        let mut index = 0u32;
        while at < end {
            // 残りは、8 の倍数へ上げた表の位置から数える。位置がずれた表では、ファイルの終わりより先の 0 を読む。
            if self.size.saturating_sub(at.saturating_sub(base)) < HEADER {
                return Enumerated::Broken(listed);
            }
            let length = partial_length(self.file, at);
            let byte = |add: usize| self.file.get(at.saturating_add(add)).copied().absent(Absent::PastEnd, 0);
            let kind = u16::from_le_bytes([byte(6), byte(7)]);
            if match wanted {
                Wanted::Any => true,
                Wanted::Only(only) => only == kind,
                Wanted::Refused => false,
            } {
                listed.push(index);
            }
            index = index.saturating_add(1);
            let Some(next) = following(at, length).filter(|_| length != 0) else { return Enumerated::Broken(listed) };
            at = next;
        }
        Enumerated::Counted(listed)
    }

    /// 番号 `index` の項目。
    ///
    /// # 契約
    /// - 後: 表がファイルの終わりで終わり、歩いた先に 12 バイトと項目の全体が表に収まれば項目 @test(walks_agree_with_the_model)
    #[must_use]
    pub fn entry(&self, index: u32) -> Option<Entry> {
        let end = self.end().filter(|end| *end == self.file.len())?;
        let mut at = self.start;
        for _ in 0..index {
            let length = u32_at(self.file, at)?;
            let next = following(at, length)?;
            // 長さ 0 の項目より先へは進まない。
            if next == at {
                break;
            }
            at = next;
        }
        at.checked_add(COPIED).filter(|to| *to <= end)?;
        let length = u32_at(self.file, at)?;
        at.checked_add(usize::try_from(length).ok()?).filter(|to| *to <= end)?;
        Some(Entry { at, length })
    }

    /// 足すときに数える項目の数と、表の終わりまで数えられたか。
    pub(super) fn counted(&self) -> (u32, bool) {
        let mut count = 0u32;
        let Some(end) = self.end() else { return (count, false) };
        let mut at = self.start;
        while at < end && self.size != 0 {
            let length = partial_length(self.file, at);
            let Some(next) = following(at, length).filter(|_| length != 0) else { return (count, false) };
            count = count.saturating_add(1);
            at = next;
        }
        (count, true)
    }
}
