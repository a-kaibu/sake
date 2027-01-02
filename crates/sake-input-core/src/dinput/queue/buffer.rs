//! バッファ付きの入力を溜めて読む。

use sake_num::host_len;
use sake_save::Save;
use super::*;

/// DIDEVICEOBJECTDATA の中身 (uAppData は常に -1)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Item {
    /// dwOfs。
    pub offset: u32,
    /// dwData。
    pub data: u32,
    /// dwTimeStamp と dwSequence。
    pub stamp: Stamp,
}

/// 読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taking {
    /// 多くて何個か。
    pub want: u32,
    /// 読んでも残すか。
    pub peek: bool,
}

/// 読み取りの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    /// 前の読み取りの後で出来事を捨てたか。
    pub overflowed: bool,
    /// 読んだ出来事 (古い順)。
    pub items: Vec<Item>,
}

/// 大きさ (DIPROP_BUFFERSIZE) が決まったバッファ。持てる出来事は大きさより一つ少なく、古いものから捨てる。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Buffer {
    pub(super) size: u32,
    pub(super) items: Vec<Item>,
    pub(super) overflow: bool,
}

impl Buffer {
    /// 大きさ `size` の空のバッファ。
    #[must_use]
    pub const fn new(size: u32) -> Buffer {
        Buffer { size, items: Vec::new(), overflow: false }
    }

    /// 大きさ (0 は緩衝しない)。
    #[must_use]
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// 出来事を一つ入れる。
    ///
    /// # 契約
    /// - 後: 緩衝しなければ何もしない。他は新しい方から `size - 1` 個を持ち、捨てたら次の読み取りで知らせる @test(the_buffer_keeps_the_newest) @test(sake::guests dinputdata::the_default_host_matches_windows)
    pub fn push(&mut self, item: Item) {
        let Some(room) = self.size.checked_sub(1) else { return };
        self.items.push(item);
        let over = self.items.len().saturating_sub(host_len(room));
        if over > 0 {
            self.items.drain(..over);
            self.overflow = true;
        }
    }

    /// `taking` の分を読む。
    ///
    /// # 契約
    /// - 後: 古い順に多くて `want` 個。捨てた知らせは、何個読んでも、残しても、一度だけ @test(reading_clears_the_overflow_once) @test(sake::guests dinputdata::the_default_host_matches_windows)
    pub fn read(&mut self, Taking { want, peek }: Taking) -> Read {
        let count = self.items.len().min(host_len(want));
        let overflowed = self.overflow;
        self.overflow = false;
        let items = if peek { self.items.iter().take(count).copied().collect() } else { self.items.drain(..count).collect() };
        Read { overflowed, items }
    }
}
